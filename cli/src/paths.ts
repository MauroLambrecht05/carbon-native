// Locates the carbon-native repo root + runtime binaries.
// All paths are computed relative to *this file's location* so the CLI works
// no matter where the user invokes it from.

import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// When running as a `bun build --compile` standalone binary, `import.meta.url`
// resolves to a synthetic path inside the binary (e.g. `B:/~BUN/root/...`),
// NOT the on-disk location of the .exe. Detect that case and fall back to
// `process.execPath`, which always points to the actual carbon.exe location:
//     <CARBON_ROOT>/cli/dist/carbon.exe  → CARBON_ROOT is two levels up.
// In source mode (unbundled .ts via bun-runtime), use import.meta.url:
//     <CARBON_ROOT>/cli/src/paths.ts     → CARBON_ROOT is two levels up.
function resolveCarbonRoot(): string {
  const metaUrl = import.meta.url;
  // Bun's compiled-binary VFS uses paths like:
  //   POSIX:   file:///$bunfs/root/<name>
  //   Windows: file:///B:/~BUN/root/<name>     (URL-encoded as %7EBUN)
  const isCompiled =
    metaUrl.includes("/$bunfs/") ||
    metaUrl.includes("/~BUN/") ||
    metaUrl.includes("/%7EBUN/") ||
    metaUrl.includes("/%7Ebun/");
  const anchorDir = isCompiled
    ? dirname(process.execPath)            // <root>/cli/dist
    : dirname(fileURLToPath(metaUrl));     // <root>/cli/src
  return resolve(anchorDir, "..", "..");
}

export const CARBON_ROOT = resolveCarbonRoot();
export const RUNTIMES_DIR = join(CARBON_ROOT, "runtimes");
export const TOOLS_DIR = join(CARBON_ROOT, "tools");
export const SCRIPTS_DIR = join(CARBON_ROOT, "scripts");

/** Backend name → which dir under runtimes/ + which exe to spawn. */
export const BACKENDS = {
  webview2: { dir: "webview2", bin: "carbon-runtime.exe" },
  mini:     { dir: "mini",     bin: "carbon-mini.exe" },
  verso:    { dir: "verso",    bin: "carbon-runtime-verso.exe" },
  term:     { dir: "term",     bin: "carbon-term.exe" },
} as const;

export type BackendName = keyof typeof BACKENDS;

export function isBackend(name: string): name is BackendName {
  return name in BACKENDS;
}

/** Path to the runtime binary (whether or not it exists). */
export function runtimeBinaryPath(backend: BackendName): string {
  const { dir, bin } = BACKENDS[backend];
  return join(RUNTIMES_DIR, dir, "target", "release", bin);
}

/** Path to the runtime's Cargo crate dir. */
export function runtimeCargoDir(backend: BackendName): string {
  return join(RUNTIMES_DIR, BACKENDS[backend].dir);
}

/** True if the runtime binary has been built. */
export function runtimeBinaryExists(backend: BackendName): boolean {
  return existsSync(runtimeBinaryPath(backend));
}
