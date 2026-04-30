// `carbon run` — build everything that needs building, then launch the runtime.
// One command instead of `bun install && bun run vite:build && bun run shell:build && cargo build --release && ./carbon-runtime`.

import { loadCarbonConfig } from "../config.ts";
import { log, c } from "../log.ts";
import { isBackend } from "../paths.ts";
import { start } from "../spawn.ts";
import { buildProject, ensureNodeModules, ensureRuntime } from "../steps.ts";

interface Args {
  projectDir: string;
  runtimeOverride?: string;
  force: boolean;
  noBabelCache: boolean;
}

function parseArgs(rest: string[]): Args {
  let projectDir = process.cwd();
  let runtimeOverride: string | undefined;
  let force = false;
  let noBabelCache = false;
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (a === "--runtime" || a === "-r") {
      runtimeOverride = rest[++i];
    } else if (a.startsWith("--runtime=")) {
      runtimeOverride = a.slice("--runtime=".length);
    } else if (a === "--force" || a === "--no-cache" || a === "-f") {
      force = true;
    } else if (a === "--no-babel-cache") {
      noBabelCache = true;
    } else if (!a.startsWith("-")) {
      projectDir = a;
    }
  }
  return { projectDir, runtimeOverride, force, noBabelCache };
}

export async function runCommand(rest: string[]): Promise<number> {
  const { projectDir, runtimeOverride, force, noBabelCache } = parseArgs(rest);

  const cfg = loadCarbonConfig(projectDir);
  const backend = runtimeOverride ?? cfg.runtime.backend;
  if (!isBackend(backend)) {
    log.error(`Unknown runtime: "${backend}". Valid: webview2, mini, verso.`);
    return 1;
  }

  log.info(
    `${c.bold("carbon run")} — app ${c.cyan(cfg.app.name)} v${cfg.app.version} on ${c.magenta(backend)} backend`,
  );

  try {
    await ensureNodeModules(projectDir);
    const exe = await ensureRuntime(backend);
    await buildProject(projectDir, backend, {
      bytecode: cfg.runtime.bytecode,
      force,
      noBabelCache,
    });

    log.info(`launching runtime…`);
    log.step(c.dim(exe));
    log.raw("");

    const child = start(exe, [projectDir]);

    // Forward Ctrl-C to the runtime so it can shut down cleanly.
    const onSig = () => {
      try { child.kill(); } catch {}
    };
    process.on("SIGINT", onSig);
    process.on("SIGTERM", onSig);

    return await new Promise<number>((resolve) => {
      child.on("close", (code) => resolve(code ?? 0));
    });
  } catch (e: any) {
    log.error(e.message ?? String(e));
    return 1;
  }
}
