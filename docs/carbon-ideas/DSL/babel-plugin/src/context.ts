// Shared per-build context. Caches plugin manifests and accumulates
// permissions / asset references / worker registrations across all
// visited modules in one Babel run.
//
// A single instance is created per `(carbon.config.ts, runtime)` key
// and reused across all files in the same build. The CLI invalidates
// or rebuilds the context on incremental changes.

import { resolve, dirname } from "node:path";
import { writeFileSync, existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";

import { ManifestCache, type PluginManifest } from "./manifest";
import { PermissionSet } from "./permission-set";
import { AssetGraph } from "./asset-graph";
import { WorkerRegistry } from "./worker-registry";

export interface Options {
  /** Path to the app's `carbon.config.ts` — used to discover plugins. */
  config?: string;
  /** Where to write the aggregated manifests. */
  outDir?: string;
  /** Reactive runtime: "solid" (default) or "char". */
  runtime?: "solid" | "char";
  /** Project root override (defaults to dirname(config)). */
  projectRoot?: string;
  /** Custom permission categories the project opts into. */
  customPermissionCategories?: string[];
  /** Asset MIMEs accepted in addition to the default set. */
  extraAssetMimes?: string[];
  /** Modules considered "worker-safe" beyond the built-in list. */
  workerSafeModules?: string[];
}

export class BuildContext {
  readonly plugins: Map<string, PluginManifest>;
  readonly permissions: PermissionSet;
  readonly assets: AssetGraph;
  readonly workers: WorkerRegistry;
  readonly manifests = new ManifestCache();
  readonly runtime: "solid" | "char";
  readonly projectRoot: string;
  readonly outDir: string;
  readonly workerSafeModules: ReadonlySet<string>;

  /** Cache of native references per file, keyed by abs file path. Used
   *  by `flush()` for "declared but never used" diagnostics. */
  readonly nativeRefs = new Map<string, Map<string, Set<string>>>();

  private static singletons = new Map<string, BuildContext>();

  private constructor(opts: Options) {
    this.runtime = opts.runtime ?? "solid";
    this.projectRoot = resolve(
      opts.projectRoot ??
        (opts.config ? dirname(opts.config) : process.cwd()),
    );
    this.outDir = resolve(opts.outDir ?? join(this.projectRoot, "dist"));
    this.workerSafeModules = new Set(opts.workerSafeModules ?? []);

    this.plugins = this.manifests.loadAll(this.projectRoot);
    this.permissions = new PermissionSet({
      customCategories: opts.customPermissionCategories,
    });
    this.assets = new AssetGraph(this.projectRoot, {
      allowedMimes: opts.extraAssetMimes
        ? new Set([...opts.extraAssetMimes])
        : undefined,
    });
    this.workers = new WorkerRegistry();
  }

  /**
   * Acquire (or reuse) the singleton context for this build. Keying on
   * the resolved config path lets multiple Carbon apps coexist in one
   * monorepo without sharing state.
   */
  static acquire(opts: Options): BuildContext {
    const key = resolve(opts.config ?? "default");
    let ctx = this.singletons.get(key);
    if (!ctx) {
      ctx = new BuildContext(opts);
      this.singletons.set(key, ctx);
    }
    return ctx;
  }

  static load(opts: Options): BuildContext {
    return this.acquire(opts);
  }

  /**
   * Look up a command on a plugin. Returns null if either the plugin or
   * the command is unknown — caller surfaces the diagnostic with proper
   * source span.
   */
  resolveCommand(plugin: string, cmd: string) {
    const m = this.plugins.get(plugin);
    if (!m) return null;
    const c = m.commands.get(cmd);
    if (!c) return null;
    return { plugin: m, command: c };
  }

  resolveEvent(plugin: string, evt: string) {
    const m = this.plugins.get(plugin);
    if (!m) return null;
    const e = m.events.get(evt);
    if (!e) return null;
    return { plugin: m, event: e };
  }

  /**
   * Pull in the implied permissions for a plugin (transitively across
   * `[plugin-deps]`). Each contributes via `permissions.add`.
   */
  importPluginPermissions(name: string, file: string): void {
    const seen = new Set<string>();
    const queue = [name];
    while (queue.length > 0) {
      const cur = queue.pop()!;
      if (seen.has(cur)) continue;
      seen.add(cur);
      const m = this.plugins.get(cur);
      if (!m) continue;
      this.permissions.add(`plugin:${m.name}`, { kind: "implied", via: cur, file });
      for (const p of m.permissions) {
        this.permissions.add(p, { kind: "implied", via: cur, file });
      }
      for (const dep of m.pluginDeps) queue.push(dep);
    }
  }

  /** Track that `file` referenced `<plugin>.<symbol>` for usage diagnostics. */
  recordNativeRef(file: string, plugin: string, symbol: string): void {
    let perFile = this.nativeRefs.get(file);
    if (!perFile) this.nativeRefs.set(file, (perFile = new Map()));
    let set = perFile.get(plugin);
    if (!set) perFile.set(plugin, (set = new Set()));
    set.add(symbol);
  }

  /** Flush manifests to `outDir/.permissions.json` etc. Idempotent. */
  flush(): void {
    if (!existsSync(this.outDir)) mkdirSync(this.outDir, { recursive: true });
    writeFileSync(
      join(this.outDir, ".permissions.json"),
      JSON.stringify(this.permissions.serialise(), null, 2),
    );
    writeFileSync(
      join(this.outDir, ".assets.json"),
      JSON.stringify(this.assets.serialise(), null, 2),
    );
    writeFileSync(
      join(this.outDir, ".workers.json"),
      JSON.stringify(this.workers.serialise(), null, 2),
    );
  }
}
