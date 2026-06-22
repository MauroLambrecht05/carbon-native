// Shared steps used by `build` and `run`. Each is idempotent: if there's
// nothing to do the step prints a hint and returns.

import { existsSync, mkdirSync, unlinkSync } from "node:fs";
import { join } from "node:path";
// vite is dynamic-imported inside `buildVite` so cache-hit `carbon build`
// runs do not pay the ~200 ms vite + rollup module-evaluation cost.
import { log, c } from "./log.ts";
import { run as spawnRun } from "./spawn.ts";
import {
  artifactsExist,
  computeCacheKey,
  expectedArtifacts,
  readCache,
  writeCache,
} from "./cache.ts";
import {
  runtimeBinaryExists,
  runtimeBinaryPath,
  runtimeCargoDir,
  type BackendName,
} from "./paths.ts";

/** `bun install` if node_modules doesn't exist yet. */
export async function ensureNodeModules(projectDir: string): Promise<void> {
  const pkgJson = join(projectDir, "package.json");
  if (!existsSync(pkgJson)) return;  // no JS deps to install
  const nodeModules = join(projectDir, "node_modules");
  if (existsSync(nodeModules)) return;
  log.step(`installing dependencies (bun install)…`);
  const { code } = await spawnRun("bun", ["install"], { cwd: projectDir });
  if (code !== 0) throw new Error(`bun install failed (exit ${code})`);
}

/** `cargo build --release` for the chosen backend if its binary doesn't exist yet. */
export async function ensureRuntime(backend: BackendName): Promise<string> {
  const exe = runtimeBinaryPath(backend);
  if (runtimeBinaryExists(backend)) return exe;

  log.step(`runtime binary not built — running cargo build --release for ${c.bold(backend)}…`);
  const dir = runtimeCargoDir(backend);
  const { code } = await spawnRun("cargo", ["build", "--release"], { cwd: dir });
  if (code !== 0) throw new Error(`cargo build for ${backend} failed (exit ${code})`);
  if (!existsSync(exe)) {
    throw new Error(`cargo finished but binary not at expected path: ${exe}`);
  }
  return exe;
}

/**
 * Run our bun-build + Babel pipeline. Replaces Vite for the carbon-mini
 * backend — same plugin chain (carbon-transforms + carbon-tailwind +
 * babel-preset-solid universal), without Vite + Rollup's config-load and
 * graph-build overhead. See build-pipeline.ts for the gory bits.
 */
async function buildMiniBundle(
  projectDir: string,
  opts: { noBabelCache?: boolean } = {},
): Promise<void> {
  const candidates = [
    // .ctsx is carbon-mini's custom DSL extension — checked first so
    // projects that use it win over a leftover .tsx with the same name.
    "src/main.ctsx", "src/App.ctsx", "src/index.ctsx",
    "main.ctsx", "App.ctsx", "index.ctsx",
    // main.tsx wins over App.tsx so React projects (which split into
    // App.tsx-component + main.tsx-entry per Vite/CRA convention) pick
    // the entry that actually calls render(). For single-file presets
    // (blank, native) only one of these exists, so order doesn't matter.
    "src/main.tsx", "src/App.tsx", "src/index.tsx", "src/counter.tsx",
    "main.tsx", "App.tsx", "index.tsx", "counter.tsx",
  ];
  const entry = candidates.find((c) => existsSync(join(projectDir, c)));
  if (!entry) {
    log.warn(`no entry .tsx found (looked for ${candidates.join(", ")}) — skipping bundle build`);
    return;
  }
  log.step(`building ${entry} → dist/bundle.js (bun + babel)…`);
  // Lazy import so non-mini cache-hit runs do not pay the ~50 ms Babel +
  // preset-solid module-evaluation cost.
  const { buildBundleWithBabel } = await import("./build-pipeline.ts");
  await buildBundleWithBabel({
    projectDir,
    entry,
    outFile: "dist/bundle.js",
    solid: { generate: "universal", moduleName: "carbon-mini-runtime" },
    noBabelCache: opts.noBabelCache,
  });
}

/** Run Vite's programmatic build. */
async function buildVite(projectDir: string): Promise<void> {
  log.step(`building UI bundle (vite)…`);
  const { build: viteBuild } = await import("vite");
  await viteBuild({
    root: projectDir,
    logLevel: "warn",
    configFile: existsSync(join(projectDir, "vite.config.ts"))
      ? join(projectDir, "vite.config.ts")
      : existsSync(join(projectDir, "vite.config.js"))
      ? join(projectDir, "vite.config.js")
      : undefined,
  });
}

/** Bun-build src/shell.ts → dist/shell.js, if shell.ts exists. */
async function buildShell(projectDir: string): Promise<void> {
  const shellSrc = join(projectDir, "src", "shell.ts");
  if (!existsSync(shellSrc)) return;
  log.step(`building shell.js (bun)…`);
  const { code } = await spawnRun(
    "bun",
    [
      "build",
      "src/shell.ts",
      "--target=browser",
      "--format=esm",
      "--outdir",
      "dist",
    ],
    { cwd: projectDir },
  );
  if (code !== 0) throw new Error(`bun build shell.ts failed (exit ${code})`);
}

/**
 * Single-bundle build for backends that don't use Vite (mini today).
 * Looks for a conventional entry file at the project root and bun-builds
 * it to dist/bundle.js — mini's runtime reads that path directly.
 */
async function buildBundle(projectDir: string): Promise<void> {
  const candidates = [
    // .ctsx is carbon-mini's custom DSL extension — checked first so
    // projects that use it win over a leftover .tsx with the same name.
    "src/main.ctsx", "src/App.ctsx", "src/index.ctsx",
    "main.ctsx", "App.ctsx", "index.ctsx",
    // main.tsx wins over App.tsx so React projects (which split into
    // App.tsx-component + main.tsx-entry per Vite/CRA convention) pick
    // the entry that actually calls render(). For single-file presets
    // (blank, native) only one of these exists, so order doesn't matter.
    "src/main.tsx", "src/App.tsx", "src/index.tsx", "src/counter.tsx",
    "main.tsx", "App.tsx", "index.tsx", "counter.tsx",
  ];
  const entry = candidates.find((c) => existsSync(join(projectDir, c)));
  if (!entry) {
    log.warn(`no entry .tsx found (looked for ${candidates.join(", ")}) — skipping bundle build`);
    return;
  }
  log.step(`building ${entry} → dist/bundle.js (bun)…`);
  const { code } = await spawnRun(
    "bun",
    [
      "build",
      entry,
      "--target=browser",
      "--format=esm",
      "--outfile=dist/bundle.js",
    ],
    { cwd: projectDir },
  );
  if (code !== 0) throw new Error(`bun build failed (exit ${code})`);
}

/**
 * Optional post-build step: compile the JS bundle to lz4-compressed QuickJS
 * bytecode (.qbc.zst). Only runs when [runtime] bytecode = true in carbon.toml
 * AND the chosen backend supports it (mini today; webview2 + verso could later).
 *
 * Invokes `<runtime-binary> --compile-bundle <input> <output>` so the same
 * QuickJS version compiles + runs the bytecode (avoids version-mismatch errors).
 */
async function compileBytecode(projectDir: string, backend: BackendName): Promise<void> {
  const exe = runtimeBinaryPath(backend);
  if (!existsSync(exe)) {
    log.warn(`bytecode requested but ${exe} not built yet — skipping`);
    return;
  }
  // Find the JS bundle the runtime would otherwise load.
  const candidates = [
    join(projectDir, "dist", "bundle.js"),
    join(projectDir, "dist", "shell.js"),
  ];
  const inputJs = candidates.find((c) => existsSync(c));
  if (!inputJs) {
    log.warn(`bytecode requested but no dist/bundle.js or dist/shell.js found — skipping`);
    return;
  }
  // Drop the .js extension, append .qbc.zst.
  const outputQbc = inputJs.replace(/\.js$/, ".qbc.zst");
  // Remove any stale .qbc.zst before re-compiling so the runtime never picks up
  // an out-of-date file if the compile fails halfway.
  try { unlinkSync(outputQbc); } catch {}
  log.step(`compiling ${inputJs} → ${outputQbc} (bytecode + lz4)…`);
  const { code } = await spawnRun(exe, ["--compile-bundle", inputJs, outputQbc]);
  if (code !== 0) throw new Error(`bytecode compile failed (exit ${code})`);
}

/**
 * Dispatch the build step based on project shape:
 *   - Has vite.config.{ts,js}     → vite build (UI) + bun build shell.ts (shell)
 *   - No vite config              → bun build a single entry → dist/bundle.js
 *
 * Both shapes are valid carbon apps; the runtime that reads them knows where
 * to find the artifacts (see runtimes/<backend>/src/main.rs for the load paths).
 *
 * Wraps the actual build in a content-hash cache: if no source file has
 * changed (and the runtime + CLI haven't changed) since the last successful
 * build, skips Vite + bun build + bytecode compile entirely. Restores the
 * full ~700 ms `carbon run` overhead to ~10 ms (just hash + spawn).
 */
export async function buildProject(
  projectDir: string,
  backend: BackendName,
  opts: { bytecode?: boolean; force?: boolean; noBabelCache?: boolean } = {},
): Promise<void> {
  const bytecode = !!opts.bytecode;
  const t0 = performance.now();
  const key = computeCacheKey(projectDir, backend, bytecode);
  const tHash = performance.now() - t0;

  if (!opts.force) {
    const prev = readCache(projectDir);
    if (prev && prev.key === key && artifactsExist(projectDir, prev.artifacts)) {
      log.step(
        `${c.green("cache hit")} (key ${key.slice(0, 12)}, ${tHash.toFixed(0)} ms hash) — skipping rebuild`,
      );
      return;
    }
  }

  // Cache miss — actually build.
  mkdirSync(join(projectDir, "dist"), { recursive: true });
  const hasVite = existsSync(join(projectDir, "vite.config.ts"))
                || existsSync(join(projectDir, "vite.config.js"));
  // The mini backend gets the bun-build + Babel pipeline whether or not it
  // has a vite.config.ts — its config (solid universal mode + carbon plugins)
  // is fixed and the new pipeline implements that chain natively. Other
  // backends (webview2, verso) still use Vite for the UI bundle since they
  // ship features the new pipeline does not (HTML emission, asset handling).
  if (backend === "mini" && process.env.CARBON_USE_VITE !== "1") {
    await buildMiniBundle(projectDir, { noBabelCache: opts.noBabelCache });
  } else if (hasVite) {
    await buildVite(projectDir);
    await buildShell(projectDir);
  } else {
    await buildBundle(projectDir);
  }
  if (bytecode) {
    await compileBytecode(projectDir, backend);
  }

  // Persist the cache entry.
  const artifacts = expectedArtifacts(projectDir, bytecode);
  writeCache(projectDir, key, artifacts);
}
