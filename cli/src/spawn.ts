// Thin wrapper around node:child_process.spawn that returns a Promise<exitCode>.
// We use this for subprocesses that print to the terminal directly (cargo build,
// bun build, the runtime itself).

import { spawn, type SpawnOptions, type ChildProcess } from "node:child_process";

export interface SpawnResult {
  code: number;
  signal: NodeJS.Signals | null;
}

export function run(
  cmd: string,
  args: string[],
  opts: SpawnOptions = {},
): Promise<SpawnResult> {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd, args, {
      stdio: "inherit",
      shell: process.platform === "win32",  // resolves cargo.exe / bun.exe via PATHEXT
      ...opts,
    });
    child.on("error", (err) => reject(err));
    child.on("close", (code, signal) => {
      resolve({ code: code ?? 0, signal });
    });
  });
}

/** Spawns a process and returns the handle so the caller can attach signal handlers / kill it. */
export function start(
  cmd: string,
  args: string[],
  opts: SpawnOptions = {},
): ChildProcess {
  return spawn(cmd, args, {
    stdio: "inherit",
    shell: process.platform === "win32",
    ...opts,
  });
}
