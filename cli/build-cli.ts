// build-cli.ts - drives `bun build --compile` for the carbon CLI.
//
// This produces a self-contained ~115 MB carbon.exe at cli/dist/carbon.exe.
// The compiled binary is ONLY required for distribution to environments that
// don't have bun installed - locally, `bun src/index.ts` (via the wrapper at
// scripts/carbon{,.cmd}) is faster on Windows because bun's compiled-binary
// startup adds ~250 ms of overhead vs. the bun-runtime path.
//
// Usage:
//   bun run build:cli            (just compile)
//   bun run build:cli -- --bench (compile + benchmark cache-hit wallclock)
//
// Flags chosen + why:
//   --compile                          produce a single-binary
//   --minify                           shave ~3-4 MB; minor startup win
//   --sourcemap=external               keep cli/dist/index.js.map for stack-trace decoding
//   --external lightningcss            optional vite dep; only loaded for CSS minification
//   --external fsevents                Mac-only watcher; safe to drop on every platform
//   --external @babel/preset-typescript  babel does require("@babel/preset-typescript/package.json")
//                                        in a try/catch (only triggered for .cts config files);
//                                        we don't ship that preset and never hit the catch path

import { spawn } from "node:child_process";
import { existsSync, statSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const CLI_DIR = __dirname;
const OUT = join(CLI_DIR, "dist", process.platform === "win32" ? "carbon.exe" : "carbon");

const FLAGS = [
  "build",
  "--compile",
  "--minify",
  "--sourcemap=external",
  "--external", "lightningcss",
  "--external", "fsevents",
  "--external", "@babel/preset-typescript",
  join(CLI_DIR, "src", "index.ts"),
  "--outfile", OUT,
];

function fmtMs(ms: number): string {
  return `${ms.toFixed(0).padStart(5)} ms`;
}

async function compile(): Promise<void> {
  console.log(`carbon-cli: bun ${FLAGS.join(" ")}`);
  const t0 = performance.now();
  const code = await new Promise<number>((resolve, reject) => {
    // shell:true on Windows so we resolve `bun` via PATHEXT (could be bun.ps1,
    // bun.cmd, or bun.exe depending on how the user installed it).
    const p = spawn("bun", FLAGS, { stdio: "inherit", shell: process.platform === "win32" });
    p.on("error", reject);
    p.on("exit", (c) => resolve(c ?? 0));
  });
  const t1 = performance.now();
  if (code !== 0) {
    console.error(`compile failed with exit ${code}`);
    process.exit(code);
  }
  if (!existsSync(OUT)) {
    console.error(`compile reported success but ${OUT} doesn't exist`);
    process.exit(1);
  }
  const sz = statSync(OUT).size;
  console.log(`carbon-cli: compiled in ${(t1 - t0).toFixed(0)} ms`);
  console.log(`carbon-cli: ${OUT} (${(sz / 1024 / 1024).toFixed(1)} MB)`);
}

async function bench(): Promise<void> {
  // Look for examples/mini-counter as the bench harness.
  const repoRoot = join(CLI_DIR, "..");
  const project = join(repoRoot, "examples", "mini-counter");
  if (!existsSync(project)) {
    console.error(`bench: no project at ${project}`);
    return;
  }
  console.log(`carbon-cli: benchmarking cache-hit \`carbon build\` in ${project}`);

  // Warm up filesystem caches.
  for (let i = 0; i < 2; i++) {
    await runBuild("bun", project);
    await runBuild(OUT, project);
  }

  const N = 5;
  const tBun: number[] = [];
  const tExe: number[] = [];
  for (let i = 0; i < N; i++) tBun.push(await runBuild("bun", project));
  for (let i = 0; i < N; i++) tExe.push(await runBuild(OUT, project));

  const avg = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;
  const min = (xs: number[]) => Math.min(...xs);

  console.log("");
  console.log(`Path                                    n=${N}  avg            min`);
  console.log(`bun src/index.ts (lazy-loaded entry)    ${tBun.map(fmtMs).join("  ")}  avg ${fmtMs(avg(tBun))}  min ${fmtMs(min(tBun))}`);
  console.log(`compiled carbon.exe                     ${tExe.map(fmtMs).join("  ")}  avg ${fmtMs(avg(tExe))}  min ${fmtMs(min(tExe))}`);
}

function runBuild(invoker: string, project: string): Promise<number> {
  return new Promise((resolve, reject) => {
    const isBun = invoker === "bun";
    const args = isBun
      ? [join(CLI_DIR, "src", "index.ts"), "build"]
      : ["build"];
    const t0 = performance.now();
    // shell:true on Windows for the `bun` invocation so we hit PATHEXT.
    // For the compiled .exe, no shell needed (we have the absolute path).
    const p = spawn(invoker, args, {
      cwd: project,
      stdio: "ignore",
      shell: process.platform === "win32" && isBun,
    });
    p.on("error", reject);
    p.on("exit", (code) => {
      const t1 = performance.now();
      if (code !== 0) reject(new Error(`exit ${code}`));
      else resolve(t1 - t0);
    });
  });
}

const wantBench = process.argv.includes("--bench");
await compile();
if (wantBench) await bench();
