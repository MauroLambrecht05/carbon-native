// `carbon build` — same as `run` minus the spawn. Ensures everything is
// built so the user can copy dist/ + the runtime binary to a deploy target.

import { loadCarbonConfig } from "../config.ts";
import { log, c } from "../log.ts";
import { isBackend, runtimeBinaryPath } from "../paths.ts";
import { buildProject, ensureNodeModules, ensureRuntime } from "../steps.ts";

export async function buildCommand(rest: string[]): Promise<number> {
  let projectDir = process.cwd();
  let runtimeOverride: string | undefined;
  let force = false;
  let noBabelCache = false;
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (a === "--runtime" || a === "-r") runtimeOverride = rest[++i];
    else if (a.startsWith("--runtime=")) runtimeOverride = a.slice("--runtime=".length);
    else if (a === "--force" || a === "--no-cache" || a === "-f") force = true;
    else if (a === "--no-babel-cache") noBabelCache = true;
    else if (!a.startsWith("-")) projectDir = a;
  }

  const cfg = loadCarbonConfig(projectDir);
  const backend = runtimeOverride ?? cfg.runtime.backend;
  if (!isBackend(backend)) {
    log.error(`Unknown runtime: "${backend}". Valid: webview2, mini, verso.`);
    return 1;
  }

  log.info(
    `${c.bold("carbon build")} — app ${c.cyan(cfg.app.name)} on ${c.magenta(backend)} backend`,
  );

  try {
    await ensureNodeModules(projectDir);
    await ensureRuntime(backend);
    await buildProject(projectDir, backend, {
      bytecode: cfg.runtime.bytecode,
      force,
      noBabelCache,
    });
    log.success(`build complete`);
    log.step(`runtime: ${c.dim(runtimeBinaryPath(backend))}`);
    log.step(`bundle:  ${c.dim(`${projectDir}/dist`)}`);
    return 0;
  } catch (e: any) {
    log.error(e.message ?? String(e));
    // AggregateError (Bun's bundler throws this) — the actual errors
    // are in .errors, not .stack/.cause.
    if (Array.isArray(e?.errors)) {
      for (const sub of e.errors) {
        const loc = sub?.position ?? sub?.location ?? null;
        const locStr = loc?.line ? ` (${loc.file ?? ""}:${loc.line}:${loc.column ?? 0})` : "";
        console.error(`  · ${sub?.name ?? ""}${locStr}: ${sub?.message ?? sub}`);
        if (sub?.stack && process.env.CARBON_DEBUG) console.error(sub.stack);
      }
    } else if (e?.stack) {
      console.error(e.stack);
    }
    return 1;
  }
}
