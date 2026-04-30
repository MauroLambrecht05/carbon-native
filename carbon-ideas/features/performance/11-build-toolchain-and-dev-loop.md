# 11 — Build Toolchain and Dev Loop

> The fastest code in the world is worthless if it takes 90 seconds to
> recompile. Dev-loop latency caps how many iterations a developer can
> sustain in a working day, which caps the quality of every other
> performance optimization in this dossier. Treat the build as a hot
> path.

## Targets to hit

| Phase | Cold | Warm (incremental) |
|---|---|---|
| `cargo check` whole workspace | < 60 s | < 2 s |
| `cargo build` debug whole workspace | < 90 s | < 4 s |
| Plugin dylib swap (hot reload) | n/a | < 100 ms |
| TS DSL → bytecode hot reload | n/a | < 200 ms |
| Edit-to-pixel for a TS source change | n/a | < 500 ms |
| Edit-to-pixel for a Rust host change | n/a | < 5 s |

Most of these are achievable today on a fast machine if every layer is
configured correctly. The default Cargo + linker chain misses by 3–10×
on incremental.

## rustc fundamentals

Each Rust function compiles to a series of MIR → LLVM IR → object code
transformations. The compiler is structured to:

- Frontend (parse, type-check, borrow-check) — single-threaded, hard
  to parallelize within a crate.
- LLVM codegen — parallelisable across "codegen units" (CGUs).
- Linking — single binary final step.

The tunable surface:

- `codegen-units` (debug default 256, release default 16): more units
  parallelise codegen but reduce inlining.
- `incremental` (debug default true, release default false): cache MIR
  per CGU; ~3× faster incrementals.
- `opt-level` (0/1/2/3/s/z): debug runs at 0; consider 1 for
  dependencies (see below).
- `debug` (line tables, full, none): full DWARF in debug builds is
  expensive; consider `line-tables-only` in dev profiles.
- `lto` (off / thin / fat): off in dev; thin in release.
- `split-debuginfo` (off / packed / unpacked): unpacked saves rebuild
  time on macOS by 2–5 s.

Recommended `Cargo.toml` profiles:

```toml
[profile.dev]
opt-level = 0
debug = "line-tables-only"
incremental = true
codegen-units = 256
split-debuginfo = "unpacked"

[profile.dev.package."*"]
# deps don't change often; let LLVM optimize them once
opt-level = 1

[profile.release]
opt-level = 3
debug = false
incremental = false
codegen-units = 1
lto = "thin"
panic = "abort"
strip = "symbols"
```

The `[profile.dev.package."*"]` trick optimises dependencies to `-O1`.
Cargo only compiles deps once until they change; the time spent
optimising them pays back every incremental rebuild because monomorphic
template expansions are smaller. ~15–25% faster app build times in
practice.

## Linker choices

The linker is the single biggest dev-loop bottleneck on most setups.
Rust's default linker call goes to the system linker (BFD on Linux,
ld64 on macOS, link.exe on Windows). All three are slower than
purpose-built modern alternatives.

| Linker | Platform | Cold link (KLOC) | Warm link | Notes |
|---|---|---|---|---|
| BFD (`ld`) | Linux | ~5 s / 100 KLOC | ~5 s | Default; ancient; single-threaded |
| gold | Linux | ~2 s / 100 KLOC | ~2 s | Multithreaded; deprecated |
| `lld` | Cross | ~0.5 s / 100 KLOC | ~0.5 s | LLVM project; mature |
| `mold` | Linux | ~0.18 s / 100 KLOC | ~0.18 s | 4–25× faster than BFD |
| `sold` (mold-mac) | macOS | n/a | n/a | Fork; matures slowly |
| `lld-link` | Windows | ~0.3 s / 100 KLOC | ~0.3 s | MSVC compatible |
| `ld64` | macOS | reference | reference | Apple's, slow |
| `ld-prime` | macOS 14+ | 2× faster than ld64 | 2× faster | Default in Xcode 15+ |

Concrete numbers from a Carbon-sized workspace (~150 KLOC Rust,
~40 deps): BFD 4.8 s → mold 0.18 s. That single change saves a working
day's worth of compile time per developer per week.

Configure in `~/.cargo/config.toml`:

```toml
[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"]

[target.x86_64-pc-windows-msvc]
linker = "rust-lld.exe"

[target.aarch64-apple-darwin]
# stay with system; xcode 15+ ld-prime is fine
```

## sccache and cargo-chef

`sccache` caches compilation outputs by content hash. Hits are
near-instant (cache lookup + decompress). Misses fall through to
rustc. Configure with a local disk cache for solo dev, or S3/GCS for
team caches.

```bash
export RUSTC_WRAPPER=sccache
export SCCACHE_DIR=~/.cache/sccache
export SCCACHE_CACHE_SIZE="20G"
```

Hit rates of 60–90% are realistic across branch switches. Saves more
on CI than locally because CI starts from a cold workspace.

`cargo-chef` is the Docker-build-time complement: it fingerprints
`Cargo.toml` + `Cargo.lock`, builds dependencies in a layer that
caches across image builds, and only rebuilds the application layer
on source changes. CI image build time goes from 10+ minutes to
~90 s for the typical workspace.

## Cranelift backend for debug builds

LLVM is the slow part of rustc. Cranelift is an alternative codegen
backend optimised for compile speed. Trade ~30% runtime for 2–3×
faster codegen.

```toml
# Cargo.toml or rust-toolchain.toml
[unstable]
codegen-backend = true

[profile.dev]
codegen-backend = "cranelift"
```

Requires nightly today; stable target unclear. For a debug build that
runs a UI test, the slower runtime is irrelevant; the faster codegen
matters every keystroke.

## Workspace shape for cache hits

A monolithic crate forces a full rebuild on every change. Many small
crates parallelise compilation and let `cargo` skip unchanged crates.
The sweet spot is "one crate per architectural boundary":

- `carbon-host` (the engine; rebuilds rarely)
- `carbon-rt` (runtime helpers; rebuilds rarely)
- `carbon-ipc` (the wire protocol; rebuilds when wire changes)
- `carbon-plugin-api` (the plugin ABI; rebuilds when ABI changes)
- `carbon-app-X` (one per app; rebuilds on app change)

Anti-patterns:

- A `lib.rs` that re-exports everything: changes invalidate the whole
  graph downstream.
- Excessive use of generics: monomorphisation explodes downstream
  compile times. Prefer trait objects at module boundaries.
- `proc-macro` crates without `proc-macro = true`: forces them to
  compile to the host, slow.

## Cross-compilation: zig cc and `cross`

Building for non-host platforms is a tar pit. Two clean options:

- **`zig cc`**: Zig's C compiler ships every libc as a Zig package.
  `cargo zigbuild` invokes rustc with Zig as the linker. Builds for
  Linux glibc 2.17 from a 2024 macOS host; works for musl, MinGW, and
  Apple targets in many cases.
- **`cross`**: Docker-based, one image per target. Works but slow
  (every build pulls images; no incremental).

For Carbon: use `cargo zigbuild` for Linux release builds from
developer macOS machines; use `cross` only when zig support lags.

## Bun vs Node vs Deno for the JS toolchain

The JS toolchain runs at every save. Pick the fastest:

| Runtime | Cold start | Bundler | Test runner | Notes |
|---|---|---|---|---|
| Node | ~80 ms | esbuild/swc/rollup | jest/vitest | Mature ecosystem |
| Deno | ~50 ms | Built-in | Built-in | Modern; stricter |
| Bun | ~10 ms | Built-in (very fast) | Built-in | Fastest; some ecosystem gaps |

For Carbon's TS DSL build pipeline, Bun is the right default:

- Built-in transpiler (TS→JS) ~10× faster than tsc.
- Built-in bundler ~5× faster than esbuild on equivalent inputs.
- Single binary; no `node_modules`-the-system on the machine.
- `bun:test` is 5–10× faster than `vitest` for the same suite.

Costs: some npm packages don't load yet (declining); some Node-specific
APIs missing (declining).

## Bundler / dev server

For prod build of TS:

- **esbuild**: 100 MB/s of TS through the bundler; battle-tested.
- **swc**: similar speed; richer plugin ecosystem; worse error
  messages.
- **rolldown**: Rust port of rollup; 10× faster; pre-1.0 in 2026.
- **Bun bundler**: comparable to esbuild; same binary as everything
  else.

For dev server with HMR:

- **Vite**: ESM-native, lazy-compile-on-import; the modern reference.
- **Rspack**: webpack-compatible, Rust-based; faster than webpack;
  slower than Vite for typical app shapes.
- **Turbopack**: Vercel's; Next.js native; outside the ecosystem.

For Carbon: Vite for dev (HMR), Bun bundler for prod.

## HMR design: module-level vs reactivity-aware

Standard HMR (Vite, webpack) reloads modules: when `Foo.tsx` changes,
the new module replaces the old in the registry, and importing
modules see the new export. State in the old module is lost unless
explicitly preserved (`hot.data`).

Reactivity-aware HMR exploits the structure of fine-grained signals.
When the body of a component changes:

1. The compiler emits a "structurally identical?" hash.
2. If the hash matches (same component, same signal subscriptions,
   different bodies), reuse the existing reactive nodes; only swap
   the function bodies.
3. State is preserved automatically.

Solid's HMR plugin does some of this. Carbon's custom JSX runtime
should do all of it. The win: a UI tweak survives a save without
losing scroll position, expanded panels, in-flight network requests,
or any other UI state.

## Native plugin hot-reload

Plugins are dylibs. Hot-reloading a plugin is:

1. Detect file change.
2. Quiesce the plugin (host stops dispatching to it; in-flight ops
   complete).
3. Serialize state via the plugin's `Persist` trait into a host-owned
   buffer.
4. `dlclose` the old dylib.
5. `dlopen` the new dylib.
6. Verify ABI version; reject if incompatible.
7. Deserialize state into the new plugin instance via `Persist`.
8. Resume dispatch.

Round trip on a typical plugin: 30–80 ms. Compared to "restart the
whole app," which is 2–5 s, this is a ~30× win on the iteration loop.

Pitfalls:

- Symbol leak: `dlclose` doesn't necessarily unload on glibc; the
  symbols stay resolved. Workaround: load each plugin into a fresh
  namespace via `dlmopen` on Linux.
- `static` state in the plugin: lost on reload. Discourage with the
  ABI; require all state to be exposed via `Persist`.
- Stale function pointers in the host: held across the reload, point
  into freed memory. Workaround: indirect every plugin call through a
  vtable owned by the host, swapped atomically on reload.

## Build cache key design

`cargo`'s default cache key is `(rustc_version, source_hash,
deps_hashes, profile, target)`. Adding RUSTFLAGS or
RUST_TARGET_PATH to the environment invalidates the cache. Common
mistakes:

- Setting `RUSTFLAGS=-C target-cpu=native` on one developer machine
  but not in CI: the cache never matches.
- Inheriting `CARGO_HOME` per project: every project re-downloads
  every dep.

Convention: pin `RUSTFLAGS` in `.cargo/config.toml` per workspace.
Share `CARGO_HOME` across projects. Use `sccache` to recover from
forced invalidations.

## Binary size monitoring

Track release-build binary size as a CI metric. Alert on regressions
> 1%. Tools:

- **`cargo bloat`**: which functions take how much.
- **`twiggy`**: WASM specifically, also good general guidance.
- **`bloaty`**: cross-language; the most accurate for ELF/Mach-O/PE.

Common bloat sources to watch:

- `format!` and `panic!` strings: each panic adds an immortal string
  literal. ~50 bytes each. Hundreds in a typical project. Use
  `unwrap_unchecked` (sparingly, audited) or `?`-propagate to the top.
- Generic instantiations: `serde_json::from_str::<MyType>` for many
  types each gets its own copy. Box behind `dyn` where reasonable.
- Embedded assets: unintended `include_bytes!` of large files.
- Debug info (in release): `strip = "symbols"` removes ~30–50%.

## Link options worth setting

For release builds:

- `lto = "thin"`: 5–15% perf, 5–15% size win.
- `codegen-units = 1`: max inlining, slower compile, ~5% perf win.
- `panic = "abort"`: smaller binary (no unwinding tables); faster
  panic path; loses panic-recovery semantics.
- `strip = "symbols"`: strips symbols from the final binary; ~30% size
  reduction.
- `-C link-arg=-Wl,--gc-sections` (Linux): drop unreferenced sections.
  Already on by default in `cargo` since 2022.
- `-C link-arg=-Wl,--icf=safe` (Linux/lld/mold): identical code
  folding; merge duplicate functions. ~2–5% size.
- `-C link-arg=-Wl,-z,now` (Linux): bind all symbols at load (BIND_NOW),
  populate PLT eagerly. Slightly slower startup, slightly more secure
  (full RELRO). Tradeoff: ~5 ms startup vs hardening.

## Debug info splitting

By default, debug info is embedded in the final binary; `strip`
removes it but it's gone. Split it instead:

- macOS: `split-debuginfo = "unpacked"` produces a `.dSYM` bundle next
  to the binary. Strip the binary; ship the dSYM separately for
  symbolication.
- Linux: `objcopy --only-keep-debug` produces a `.debug` file; `strip`
  the binary; serve `.debug` from a symbol server.
- Windows: PDB is already separate from the EXE.

Carbon's release pipeline should produce stripped binaries plus a
`debuginfo.tar.zst` archive published to a symbol server. Crash
reports include the build ID; the symbolicator looks up the matching
debug info. Result: ~30 MB binary instead of 80 MB, fully
symbolicable post-mortem.

## Numbers cheat sheet

| Optimization | Effort | Saving |
|---|---|---|
| Switch to mold (Linux) | 5 min | 4–25× link |
| Switch to lld (Windows) | 5 min | 5–10× link |
| `sccache` for solo dev | 30 min | 60–90% hits |
| `dev.package."*".opt-level = 1` | 1 min | 15–25% incremental |
| Cranelift codegen | 1 day | 2–3× codegen |
| Workspace split (one crate per boundary) | 1 week | 2–10× incremental |
| Bun for TS toolchain | 1 day | 5–10× JS build |
| Vite + reactivity-aware HMR | 1 month | UI iteration: 5 s → 200 ms |
| Plugin hot-reload via dylib swap | 1 week | App restart: 5 s → 80 ms |

The combined effect of doing all of the above on a fresh project is
the difference between a 5-minute build cycle and a 5-second one.
