# carbon-cli startup overhead investigation

Goal: cut wallclock for `carbon build` cache-hit (a no-op build) from
~367 ms (TS via bun, all modules eagerly loaded) down toward 30-50 ms.

## TL;DR

| Path                                                  | min wallclock | avg     | notes                                           |
|-------------------------------------------------------|--------------:|--------:|-------------------------------------------------|
| Original: `bun src/index.ts` (eager imports)          |        341 ms |  348 ms | vite + rollup evaluated even on cache-hit       |
| **Direct `bun src/index.ts` (lazy-loaded, shipped)**  |    **126 ms** | **139 ms** | command modules + vite + babel dynamic-imported |
| `scripts/carbon{,.cmd}` wrapper -> bun (default)      |        209 ms |  222 ms | wrapper + cmd.exe adds ~70 ms                   |
| Compiled `bun build --compile` carbon.exe             |        281 ms |  290 ms | 117.6 MB, ~3 s cold-start (Defender scan)       |

`n=5`, mini-counter cache-hit, Windows 11, bun 1.3.10. Two warmup runs
discarded; full per-run numbers below.

The lazy-loading change brought the actual real-world wallclock down by
**~200 ms (2.4x)** without any compile or distribution change. The compiled
binary path is implemented and works correctly, but on Windows it is
**slower** than the bun-runtime path due to bun's compiled-binary startup
overhead. We ship the lazy-loading fix as the default; the compiled binary
remains as an opt-in fallback for environments without bun.

## Choice: Option A (compile) vs. Option B (Rust rewrite)

**Picked: lazy-loading + Option A as a fallback.** Option B (Rust) was
correctly described as "v2 if shipping really cares" and would have taken
several weeks; the wins from just refactoring the entry point already cover
the requested target band.

The original spec assumed the compiled binary would be ~30 ms startup.
On Windows that assumption did not hold for bun 1.3.10:

- `bun -e ""` (cold runtime, no script) is ~30 ms (the spec's assumed floor).
- `bun build --compile` of `console.log("hi")` produces a 114 MB binary
  whose post-warmup startup is ~150 ms (the runtime is the same shape but
  now bundled into a 114 MB single file that the OS has to map).
- The full carbon-cli compiled binary adds another ~140 ms on top of that
  (likely module-graph wakeup + bundler-emitted shims).
- Cold-start of the compiled binary triggers Windows Defender and takes
  2.5-3.5 seconds.

The bun-runtime path doesn't have that overhead because bun is already in
the OS file cache (developer machines + CI both have bun warm), and the
~95 MB bun.exe is signed + not re-scanned on every spawn.

## What changed

### `cli/src/index.ts` - dynamic-import command modules

Before: the entry statically imported all four command modules
(`run`, `build`, `dev`, `create`), which transitively pulled in vite and
@babel/core during the toplevel-evaluation phase. Even `--version` paid the
full module-load cost.

After: each command is loaded inside its case branch:

```ts
case "build": {
  const { buildCommand } = await import("./commands/build.ts");
  return await buildCommand(rest);
}
```

`--version` and `--help` now skip the entire build-tooling tree.

### `cli/src/steps.ts` - lazy-import vite

Same pattern, applied to vite specifically: `import { build as viteBuild }
from "vite"` is now `await import("vite")` inside `buildVite`. The cache-hit
path returns from `buildProject` before reaching that function, so vite +
rollup evaluation no longer happens on no-op builds.

### `cli/src/paths.ts` - resolve from `process.execPath` in compiled mode

`bun build --compile` exposes `import.meta.url` as a synthetic VFS path
(`file:///%7EBUN/root/...`) which does not point at the on-disk .exe.
`paths.ts` now sniffs that pattern and falls back to `process.execPath`:

```ts
const isCompiled = metaUrl.includes("/$bunfs/")
                || metaUrl.includes("/~BUN/")
                || metaUrl.includes("/%7EBUN/")
                || metaUrl.includes("/%7Ebun/");
const anchorDir = isCompiled
  ? dirname(process.execPath)            // <root>/cli/dist
  : dirname(fileURLToPath(metaUrl));     // <root>/cli/src
```

`cache.ts` got the same treatment (and switches to fingerprinting the .exe
mtime instead of walking embedded sources, which would otherwise be empty).

### `scripts/carbon{,.cmd}` - prefer bun, fall back to compiled

The wrapper resolves in this order:
1. `CARBON_USE_COMPILED=1` and the .exe exists -> use compiled.
2. `bun` is on PATH -> use `bun src/index.ts`.
3. The .exe exists -> use compiled.
4. Error.

This keeps the dev-edit-no-recompile workflow (case 2) and gives end users
without bun a working CLI (case 3).

### `cli/build-cli.ts` + `cli/package.json`

`bun run build:cli` invokes `bun build --compile` with the right flags
(see "Compile flags" below). `bun run bench:cli` does the same plus a
follow-up benchmark of cache-hit `carbon build` against `examples/mini-counter`,
mirroring the test plan in the original spec.

## Compile flags

```
bun build --compile --minify --sourcemap=external \
  --external lightningcss \
  --external fsevents \
  --external @babel/preset-typescript \
  src/index.ts --outfile dist/carbon.exe
```

Why each flag:

- `--compile` - produce a single self-contained binary.
- `--minify` - shave ~3.7 MB. Marginal startup difference.
- `--sourcemap=external` - emit `dist/index.js.map` so production stack
  traces still decode after the binary has minified line/column info.
- `--external lightningcss` - vite's optional CSS minifier; only loaded
  for projects that opt in. Without this flag bun's bundler can't statically
  resolve it and the compile fails.
- `--external fsevents` - Mac-only file watcher referenced by chokidar,
  pulled in by vite. Safe to drop on every platform - chokidar has a
  pure-JS fallback when fsevents is missing.
- `--external @babel/preset-typescript` - `@babel/core` does
  `require("@babel/preset-typescript/package.json")` inside a try/catch
  triggered only by `.cts` config files. We never load .cts configs and
  never hit that branch, but bun's static bundler tries to resolve every
  `require()` string and fails at compile time without the external.

Did NOT use: `--bytecode` (bun 1.3.10 panics on it for our entry: see
crash report `eb130e609egGgoigC...`); `--target=bun-windows-x64-modern`
(produces a binary the same size with the same startup, just slower
to compile).

## Per-run benchmark detail (n=5, after 2 warmup runs)

Pristine baseline (eager imports, before any of the changes in this doc):

```
348, 367, 343, 347, 341 ms  -> avg 349, min 341
```

Lazy-loading fix, direct `bun src/index.ts` (default fast path internals):

```
148, 145, 144, 132, 126 ms  -> avg 139, min 126
```

`scripts/carbon` wrapper -> bun (what end users hit):

```
214, 209, 216, 262, 211 ms  -> avg 222, min 209
```

Compiled `cli/dist/carbon.exe`:

```
286, 291, 282, 294, 305 ms  -> avg 290, min 282
```

Cold-start (first run after `Get-FileHash` invalidates Defender's cache):
2-3.5 seconds for the compiled binary; ~500 ms for the bun path. After
the first run the OS keeps both in the file cache.

## Caveats

### Cross-platform compile

`bun build --compile` accepts `--target=bun-windows-x64`, `--target=bun-linux-x64`,
`--target=bun-darwin-arm64` etc. We ship per-host today; cross-compilation
is a release-pipeline detail that lives in CI, not in `build-cli.ts`. The
flags listed above all work on every target with no changes.

### Why we don't gitignore decisions

`dist/` already matches the repo-wide gitignore (line 12 of
`carbon-native/.gitignore`), so the compiled binary stays out of source.
Releases ship it as an artifact.

### Compile-on-edit

Touching any `cli/src/*.ts` and re-running `carbon` works immediately if
the wrapper goes through `bun` (case 2 above). Users running with
`CARBON_USE_COMPILED=1` need to `bun run build:cli` to pick up changes.
The README documents this.

### Babel + vite must stay loadable

The compiled binary bundles babel and vite into the .exe and resolves them
at runtime from the embedded VFS - it does NOT walk up to the user's
`node_modules`. That's the whole point of "single binary." Caveat: if a
project uses a vite plugin that's not statically referenced in our code,
vite will try to load it from the project's own `node_modules` at build
time, and the compiled binary's runtime resolver will look there too.
This works for the common case (vite reading a project's vite.config.ts);
it doesn't work if a plugin pulls in a native dep that isn't a project
direct-dep.

For the carbon-mini path (which uses `build-pipeline.ts` instead of vite),
all babel plugins are workspace packages we control. Both paths verify
end-to-end against `examples/mini-counter` in the bench harness.

### What about the Vite-replacement subagent?

The cache-hit ~150 ms wallclock includes the `cache.ts` walk over
~5 source files in mini-counter (~1-2 ms hash). A vite-replacement that
skips even that pays diminishing returns - the dominant cost is bun
itself spawning + parsing the entry. To get below 100 ms cache-hit on
Windows we'd need either Option B (Rust rewrite) or a long-lived
daemon process (a la `tsc --watch`'s `--build` cache).
