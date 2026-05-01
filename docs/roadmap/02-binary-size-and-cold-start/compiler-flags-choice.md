# Choice: compiler flags for the release profile

The release profile in `runtimes/mini/Cargo.toml` today:

```toml
[profile.release]
opt-level = "z"
lto = "fat"
codegen-units = 1
strip = "symbols"
panic = "abort"
debug = false
incremental = false
```

These choices were made when the kernel was 4× over the 1.5 MB budget — `opt-level=z` (smallest binary) was the right call because every byte mattered. Once the wgpu/audio/image extractions land and the kernel is around 1.7–1.9 MB, the budget pressure changes, and `opt-level=z` is no longer obviously correct.

This file lays out the options for `opt-level` once budget pressure relaxes. **It does not pre-decide.** It also covers the other release-profile flags, which are mostly settled — you probably won't change them.

## The `opt-level` question (the live decision)

Three values in play:

- **`z`** — smallest binary. Aggressive size optimisation: skip inlining, prefer smaller code over faster code, avoid unrolling loops.
- **`s`** — small binary, with some inlining. The middle ground.
- **`3`** — fastest code, ignoring size. Aggressive inlining, loop unrolling, vectorisation.

(There's also `2`, the default for release. Between `s` and `3`. Rarely the right choice when size matters.)

For carbon-mini's workload — a CPU-bound, mostly-event-driven kernel that spends most of its time in tiny-skia (which has its own internal SIMD), Taffy (already fast), QuickJS bytecode dispatch (interpreter loop, `opt-level` matters less because the JIT-equivalent is the bytecode), and event handling — the actual perf delta between these levels is probably small. But it's not zero.

Approximate impact on `opt-level` change (post-extraction binary, ~1.7 MB at `z`):

| `opt-level` | Binary size | Steady-state CPU |
|---|---|---|
| `z` | ~1.7 MB | baseline |
| `s` | ~1.85 MB (+150 KB) | 0–5% faster |
| `2` | ~2.05 MB (+350 KB) | 5–10% faster |
| `3` | ~2.15 MB (+450 KB) | 5–15% faster |

These are estimates; real numbers come from measuring. They suggest the binary-vs-perf tradeoff is non-trivial: 150 KB for ~5% speedup, 450 KB for ~10–15% speedup. Whether that's worth it depends on whether 1.7 MB→1.85 MB is acceptable.

The source material has a specific contradiction here: `carbon-ideas/features/performance/01-startup-and-binary.md§What to defer` recommends `-O3 + LTO + ICF`, calling `-Oz` "wrong for our case." But that doc was written assuming a Skia-bundled binary where size wasn't the binding constraint. For a 1.5 MB-budget kernel, the recommendation is reversed.

So the actual question becomes: **after extraction, is the budget pressure relaxed enough that we'd take the size hit for the speed?** And there's no universally right answer — it depends on which is more important to the project's positioning.

### Argument for staying at `z`

- The 1.5 MB pitch is a marketable line. 1.7 MB is okay; 1.85 MB starts looking like Tauri territory.
- The actual perf improvement of `s` over `z` is small (5%) on workloads we can't yet measure.
- `z` is what we have; not changing it has zero risk.
- We don't have Tracy zones yet (`tracy-instrumentation.md`). We're guessing on perf. Don't pay binary cost for guesses.

### Argument for moving to `s`

- 5% steady-state speedup is real. On 144 Hz UIs, every 5% matters.
- 150 KB out of a 1.7 MB binary is 8% — not nothing but not catastrophic.
- The "smallest binary on the market" line still works at 1.85 MB.
- `s` is what most production Rust projects use when size matters but isn't the absolute priority.

### Argument for moving to `3`

- 10–15% speedup is meaningful.
- Compounds with everything else (mimalloc, etc.).
- We're a UI framework; perf matters.

The counterargument is the same as for `s` but harder: 450 KB of size for 10% perf is a lot.

### My read (you decide)

The "boring" answer: **pick `z` until the extractions are done; pick `s` after extractions if the binary lands at ≤1.85 MB; stay at `s` indefinitely.** The case for `3` only opens up if profiling shows specific hot paths benefit substantially, in which case targeted `#[inline(always)]` annotations on those paths give you `3`-equivalent perf without the binary-wide cost.

But the call is yours.

## The other release-profile flags (mostly settled)

These don't have live decisions but it's worth being clear what they buy and why we set them as we do.

### `lto = "fat"`

LTO is link-time optimisation — the linker sees the whole program and can inline across crate boundaries, dead-code eliminate aggressively, etc. `lto=fat` is single-threaded LTO over the whole program; `lto=thin` is parallelisable LTO with slightly weaker results.

For release builds: `fat`. The build is slower (fat LTO can take 2–10x as long as thin) but produces meaningfully smaller and faster code. Acceptable for release where build-once-ship-many.

For dev builds: LTO is off (default). The build-time cost is too high for iteration.

This is settled; don't change.

### `codegen-units = 1`

Without this, rustc splits each crate into N parallel codegen units, which preserves incremental compilation but defeats some inlining. `codegen-units = 1` says "compile each crate as one unit; let LTO handle cross-crate optimization." Combined with LTO, this yields the best optimization opportunities.

Side effect: serial codegen, so single-crate compile time is longer. For release builds, fine. For dev, this is overridden (default codegen-units in dev is 256).

Settled; don't change.

### `strip = "symbols"`

Removes debug symbols from the release binary. Saves dramatic amounts of size (debug symbols can be 5–20× the size of the actual code).

The catch: stripped binaries can't be debugged with full source-level info. For crash dumps in production (per `09-distribution-and-updater/` minidump work), you ship the debug symbols separately to a symbol server. The user gets the small stripped binary; the developer at debugging time looks up symbols from the server.

Settled; this is what every shipping production binary does.

### `panic = "abort"`

When Rust code panics (`unwrap()` on a `None`, integer overflow, etc.), default behavior is to unwind the stack, calling destructors as it goes. With `panic=abort`, the program just calls `abort()` — no unwinding, no destructor cleanup.

Why we use abort:

1. **No unwinding tables in the binary.** Saves ~5% of binary size.
2. **Predictable failure.** The kernel hitting a panic is a bug; the right response is "die loudly so the supervisor can detect it" not "try to clean up and continue." Crashpad / minidump-writer can capture the abort and produce a useful crash report.
3. **Plugin safety.** If a plugin panics, abort prevents the panic from unwinding through the C ABI boundary (which is undefined behaviour in Rust). The plugin-side `catch_unwind` (`03-plugin-system/abi-design.md`) handles plugin panics correctly anyway.

Settled; this is the correct choice for a kernel.

### `debug = false`

No debug info in the release binary. Same purpose as `strip = "symbols"` — keep release binaries small.

For crash-dump generation, debug info is generated *separately* and uploaded to the symbol server (`09-distribution-and-updater/`). The release binary stays slim.

Settled.

### `incremental = false`

Disables incremental compilation for release builds. Release builds should be deterministic — the same inputs always produce the same output. Incremental compilation introduces non-determinism (the compiler reuses cached chunks of work, which can be ordered differently across runs).

For dev: incremental is on, because dev cares about iteration speed more than determinism.

Settled.

## What flags we don't have but might

### `target-cpu = x86-64-v3` (or similar)

Rust by default targets a generic x86-64 baseline (compatible with 2003-era CPUs). With `target-cpu = x86-64-v3`, you target Haswell-era (2013) which has AVX2, BMI2, FMA. Most installed x86 hardware supports v3.

Pros: SIMD-heavy code (tiny-skia, image decoders) auto-vectorises better, ~2–5% perf win on representative workloads.

Cons: drops support for pre-2013 x86 hardware. Probably fine — anyone running a 2025+ desktop app has at least a 2013 CPU.

Equivalent on ARM: `target-cpu = apple-m1` for macOS ARM, `target-cpu = neoverse-n1` for ARM Linux.

Recommend: opt in. Free perf win.

### PGO and BOLT

Profile-Guided Optimisation and Binary Layout Optimization. Both run a profile-collection pass against a representative workload, then re-build with the profile data to generate better code (PGO) or rearrange the binary's function layout for icache locality (BOLT).

Real wins (5–10% each, additive). But:

- Requires a representative workload to profile against. We don't have one yet.
- Adds CI pipeline complexity (instrumented build → profile collection → optimised build).
- The profile data goes stale; needs re-collection per release.

Not v1.0. Maybe v1.1 once we have benchmarks. Possibly never if the wins prove too marginal.

## Open sub-questions

1. **Once extraction lands, will you flip `opt-level` to `s` or stay at `z`?** Tell me; I'll write the tradeoff into the implementation.
2. **Want `target-cpu = x86-64-v3` (and equivalents)?** Free, recommended. Tell me yes or no.
3. **Is `-C panic=abort` set for plugin builds too?** It should be. Verify in the plugin scaffold templates.
4. **PGO and BOLT in CI?** Skip for v1; revisit at v1.1 with a benchmark suite to feed them.
