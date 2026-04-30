# carbon-cli

Bun-based CLI for scaffolding, building, and running carbon-native apps.

## Use

The wrapper scripts at `<repo-root>/scripts/carbon` (POSIX) and
`<repo-root>/scripts/carbon.cmd` (Windows) are the entry point. Add
`<repo-root>/scripts` to PATH and you can use `carbon` from anywhere.

```sh
carbon --version
carbon build           # build cache-aware
carbon run             # build + spawn the runtime
carbon dev             # watch + auto-rebuild
carbon create my-app   # scaffold from template
```

## Two paths

The wrapper picks one of two underlying invocations:

1. **`bun src/index.ts` (default fast path)** - ~150 ms cache-hit wallclock on
   Windows. Used whenever `bun` is on PATH. The CLI entry lazy-imports
   command modules and the heavy build deps (vite, @babel/core), so unrelated
   commands (`--version`, `--help`) and cache-hit builds skip parsing them.

2. **`cli/dist/carbon.exe` (compiled fallback)** - ~285 ms wallclock; ~118 MB.
   Used when `bun` is not on PATH, or when `CARBON_USE_COMPILED=1` is set.
   This is for distributing carbon to environments that don't have bun
   installed. On Windows the bun-runtime path is faster, so the compiled
   binary is intentionally not preferred by default.

## Building the compiled binary

```sh
cd cli
bun run build:cli              # ~1.5 s; writes cli/dist/carbon.exe
bun run bench:cli              # compile then benchmark cache-hit timings
```

The compiled binary is gitignored (`dist/` matches the repo-wide rule). Ship
it as a release artifact when you want a no-bun-install distribution.

## Editing the CLI

The wrapper resolves `bun src/index.ts` directly, so any edit you make to
`cli/src/*.ts` takes effect on the next `carbon` invocation - no recompile
step. If you have a stale `cli/dist/carbon.exe` from earlier and want to
make sure the wrapper is hitting the source, either delete it or run with
`CARBON_USE_COMPILED=0` (the default, but explicit if you've overridden it).

## Layout

```
cli/
  build-cli.ts            # `bun run build:cli` driver
  package.json
  src/
    index.ts              # entry; lazy-imports each command module
    commands/
      build.ts run.ts dev.ts create.ts
    cache.ts              # build-output cache (skip rebuild on no-change)
    config.ts             # carbon.toml loader
    paths.ts              # repo root + runtime binary path resolution
    steps.ts              # ensureNodeModules / ensureRuntime / buildProject
    build-pipeline.ts     # bun + babel pipeline (replacement for vite)
  dist/
    carbon.exe            # produced by `bun run build:cli` (gitignored)
    index.js.map          # external sourcemap for stack-trace decoding
```

See `<repo-root>/docs/history/CLI_STARTUP.md` for the full investigation
behind why we landed on this two-path setup instead of shipping the
compiled binary as the default.
