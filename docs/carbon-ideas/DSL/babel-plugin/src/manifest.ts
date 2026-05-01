// Plugin manifest loader and cache.
//
// Reads `plugin.toml` files from the project's `plugins/` directory and
// the matching `.carbon/types/plugins/<name>.d.ts` for type-string
// extraction. The cache is keyed on the absolute path of the manifest
// file plus its mtime so successive Babel runs in the same process
// (e.g. `carbon dev`) avoid re-parsing.

import { readFileSync, statSync, existsSync, readdirSync } from "node:fs";
import { join, resolve, basename } from "node:path";
import { parse as parseToml } from "smol-toml";

export interface CommandSpec {
  /** TS type string for the args object, e.g. `{ message: string }`. */
  argsType: string;
  /** TS type string for the reply object. */
  replyType: string;
  /** From [commands.<name>] description; carried into hover docs. */
  description?: string;
}

export interface EventSpec {
  /** TS type string for the payload, e.g. `number`. */
  payloadType: string;
  /** Optional explicit initial value (literal source). */
  initial?: string;
  description?: string;
}

export interface PluginManifest {
  name: string;
  version: string;
  abiVersion: number;
  commands: Map<string, CommandSpec>;
  events: Map<string, EventSpec>;
  /** Permission strings the plugin itself declares. */
  permissions: string[];
  /** Other plugins this plugin loads transitively. */
  pluginDeps: string[];
  /** Absolute path of the .toml file (for diagnostics). */
  manifestPath: string;
}

interface CacheEntry {
  mtime: number;
  manifest: PluginManifest;
}

export class ManifestCache {
  private readonly entries = new Map<string, CacheEntry>();

  /**
   * Load all plugins from `<projectRoot>/plugins/&#42;/plugin.toml`.
   * Idempotent; reuses cached entries when the file's mtime is unchanged.
   */
  loadAll(projectRoot: string): Map<string, PluginManifest> {
    const out = new Map<string, PluginManifest>();
    const pluginsDir = join(projectRoot, "plugins");
    if (!existsSync(pluginsDir)) return out;

    for (const dirent of readdirSync(pluginsDir, { withFileTypes: true })) {
      if (!dirent.isDirectory()) continue;
      const manifestPath = join(pluginsDir, dirent.name, "plugin.toml");
      if (!existsSync(manifestPath)) continue;
      const m = this.loadOne(manifestPath, projectRoot);
      out.set(m.name, m);
    }
    return out;
  }

  loadOne(manifestPath: string, projectRoot: string): PluginManifest {
    const abs = resolve(manifestPath);
    const mtime = statSync(abs).mtimeMs;
    const cached = this.entries.get(abs);
    if (cached && cached.mtime === mtime) return cached.manifest;

    const raw = readFileSync(abs, "utf8");
    const toml = parseToml(raw) as Record<string, unknown>;
    const manifest = parseManifest(toml, abs, projectRoot);
    this.entries.set(abs, { mtime, manifest });
    return manifest;
  }

  invalidate(path: string): void {
    this.entries.delete(resolve(path));
  }
}

function parseManifest(
  toml: Record<string, unknown>,
  manifestPath: string,
  projectRoot: string,
): PluginManifest {
  const pluginTable = (toml.plugin ?? {}) as Record<string, unknown>;
  const runtimeTable = (toml.runtime ?? {}) as Record<string, unknown>;
  const commandsTable = (toml.commands ?? {}) as Record<string, unknown>;
  const eventsTable = (toml.events ?? {}) as Record<string, unknown>;
  const permissionsTable = (toml.permissions ?? {}) as Record<string, unknown>;

  const name = String(pluginTable.name ?? basename(manifestPath, ".toml"));
  const dtsPath = join(projectRoot, ".carbon/types/plugins", `${name}.d.ts`);
  const types = existsSync(dtsPath)
    ? extractTypeStrings(readFileSync(dtsPath, "utf8"))
    : { commands: new Map(), events: new Map() };

  const commands = new Map<string, CommandSpec>();
  for (const [cmd, raw] of Object.entries(commandsTable)) {
    const meta = (raw ?? {}) as Record<string, unknown>;
    const declared = types.commands.get(cmd);
    commands.set(cmd, {
      argsType: declared?.args ?? "Record<string, never>",
      replyType: declared?.reply ?? "unknown",
      description: typeof meta.description === "string" ? meta.description : undefined,
    });
  }

  const events = new Map<string, EventSpec>();
  for (const [evt, raw] of Object.entries(eventsTable)) {
    const meta = (raw ?? {}) as Record<string, unknown>;
    const declared = types.events.get(evt);
    events.set(evt, {
      payloadType: declared ?? "unknown",
      initial: typeof meta.initial === "string" ? meta.initial : undefined,
      description: typeof meta.description === "string" ? meta.description : undefined,
    });
  }

  // Flatten permissions: each category yields zero or more `cat:scope[:arg]` strings.
  const permissions: string[] = [];
  for (const [category, raw] of Object.entries(permissionsTable)) {
    if (raw === false || raw == null) continue;
    if (raw === true) {
      permissions.push(`${category}:*`);
      continue;
    }
    if (Array.isArray(raw)) {
      for (const tail of raw) {
        if (typeof tail === "string") permissions.push(`${category}:${tail}`);
      }
    }
  }

  return {
    name,
    version: String(pluginTable.version ?? "0.0.0"),
    abiVersion: Number(runtimeTable.abi_version ?? 1),
    commands,
    events,
    permissions,
    pluginDeps: Array.isArray(toml["plugin-deps"])
      ? (toml["plugin-deps"] as string[]).filter((x) => typeof x === "string")
      : [],
    manifestPath,
  };
}

/**
 * A *very* small lexer for the generated `.d.ts` files. We only need to
 * recover three things:
 *
 *   - the `args:` and `reply:` type strings for each `Commands` entry;
 *   - the payload type string for each `Events` entry.
 *
 * We could pull in the TypeScript compiler API, but that's a 60+ MB
 * dependency for a job a regex can do. The .d.ts shape is fixed by our
 * generator (see docs/03-type-generation.md), so a regex is safe.
 */
function extractTypeStrings(dts: string): {
  commands: Map<string, { args: string; reply: string }>;
  events: Map<string, string>;
} {
  const commands = new Map<string, { args: string; reply: string }>();
  const events = new Map<string, string>();

  const cmdsBlock = sliceBlock(dts, /export interface Commands\s*\{/);
  if (cmdsBlock) {
    // Each entry: `name: { args: <T>; reply: <U> };`
    const re = /(\w+):\s*\{\s*args:\s*([^;]+?);\s*reply:\s*([^;]+?);?\s*\}/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(cmdsBlock)) !== null) {
      commands.set(m[1], { args: m[2].trim(), reply: m[3].trim() });
    }
  }

  const evtBlock = sliceBlock(dts, /export interface Events\s*\{/);
  if (evtBlock) {
    const re = /(\w+):\s*([^;]+?);/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(evtBlock)) !== null) {
      events.set(m[1], m[2].trim());
    }
  }

  return { commands, events };
}

function sliceBlock(src: string, start: RegExp): string | null {
  const m = start.exec(src);
  if (!m) return null;
  let depth = 1;
  let i = m.index + m[0].length;
  const begin = i;
  while (i < src.length && depth > 0) {
    const ch = src[i];
    if (ch === "{") depth++;
    else if (ch === "}") depth--;
    i++;
  }
  return depth === 0 ? src.slice(begin, i - 1) : null;
}
