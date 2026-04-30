# carbon-cli (rust hot-path)

This is the Rust implementation of the cache-hit hot path for the carbon-native CLI. It is **not** a full reimplementation of the bundler — Babel + `babel-preset-solid` + `Bun.build` stay in TypeScript and are invoked via `bun` on cache miss.

## Architecture

| Path           | What runs                                                     | Typical wall    |
|----------------|---------------------------------------------------------------|-----------------|
| Cache **HIT**  | Pure Rust: argparse → walk + sha256 → read/verify cache JSON → log | **~15 ms**      |
| Cache **MISS** | Rust does cache check, then shells to `bun cli/src/index.ts build`. Bun re-builds, writes cache. Rust resumes for spawn. | bundle time + small overhead |

This means the *common dev-loop case* (cache hit while iterating) is sub-20 ms, but the actual heavy build pipeline is unmodified.

## Cache compatibility

The cache file at `<project>/dist/.carbon-cache.json` is written in the same JSON shape as the TS CLI:

```json
{ "key": "<32-hex>", "artifacts": ["dist/bundle.js", ...], "builtAt": "<ISO-8601>" }
```

The hash inputs match `cli/src/cache.ts` exactly — same tracked extensions, same skip dirs, same iteration order, same hash format. By default the Rust CLI's CLI-fingerprint segment walks `cli/src/` the same way the bun-source TS CLI does, so caches written by either CLI register as HIT for the other. That's the spec ("byte-compatible cache file" + "users can switch back and forth").

Set `CARBON_CLI_FINGERPRINT=compiled` to instead stat the running Rust binary (matching the TS CLI's compiled-binary branch). Useful for debugging cache-key mismatches.

## Build

```sh
cd cli/rust
cargo build --release
```

Output: `cli/rust/target/release/carbon{.exe}`. Strip + thin-LTO + `panic=abort` keep the binary small (~2 MB on Windows release).

## Wiring

The `scripts/carbon` and `scripts/carbon.cmd` shells now dispatch in this order:

1. Rust binary at `cli/rust/target/release/carbon{,.exe}` if it exists
2. `bun <CARBON_ROOT>/cli/src/index.ts` (current default)
3. Compiled bun binary at `cli/dist/carbon.exe` (legacy fallback)

Force-overrides:

- `CARBON_USE_BUN=1` — skip the Rust binary, use the bun source path.
- `CARBON_USE_COMPILED=1` — use `cli/dist/carbon.exe` (legacy compiled-bun) regardless.

## Layout

```
cli/rust/
  Cargo.toml
  src/
    main.rs            — clap-free dispatch (clap is too slow for hot path; we hand-parse)
    cache.rs           — sha256 + cache JSON, byte-compatible with cli/src/cache.ts
    config.rs          — carbon.toml parsing
    paths.rs           — carbon root + runtime binary resolution
    log.rs             — picocolors-equivalent ANSI styling
    spawn.rs           — child-process helpers
    help.txt           — top-level help text (matches index.ts help)
    commands/
      build.rs         — `carbon build`
      run.rs           — `carbon run` (delegates to build with spawn=true)
      dev.rs           — `carbon dev` (watch + rebuild + respawn)
      create.rs        — stub matching the TS stub
```

## Why no clap?

clap-derive resolution adds ~5–10 ms to startup which is half the cache-hit budget. Argparse here is single-pass over a list of strings — easy to hand-roll, matches the TS impl line-for-line.
