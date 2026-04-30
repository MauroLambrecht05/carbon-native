# carbon-native — historical docs

Phase-by-phase implementation records and one-off investigations. None of
these are the **current** reference — see [`../README.md`](../README.md) for
that. They're kept here because they're useful for "why did we do it this
way?" archaeology, and because some of the design decisions only make sense
against the constraints they were made under.

## Phase docs (the build-out)

| File | What got built |
|---|---|
| `PHASE1_API.md`, `PHASE1_BENCH.md`, `PHASE1_IMPL.md` | Phase 1: GPU canvas foundation in `mini` (lazy wgpu init, offscreen render path, `<canvas>` intrinsic). |
| `PHASE1_5_BENCH.md`, `PHASE1_5_CONTRACTS.md`, `PHASE1_5_IMPL.md` | Phase 1.5: locked wire-format and bind-group-layout contracts between `carbon-three-renderer` (JS-side scene walker) and the `mini` GPU executor. |
| `PHASE2_BENCH.md`, `PHASE2_IMPL.md` | Phase 2: scene-walk, frustum culling, repeated-render perf for `carbon-three-renderer`. |
| `PHASE3_BENCH.md`, `PHASE3_BENCH.json`, `PHASE3_IMPL.md` | Phase 3: native-Rust replacements for three.js's hot math classes (`carbon-fast-math`). 2–14× speedups on `Matrix4.multiply` etc. |

## Subsystem implementations

| File | What it covers |
|---|---|
| `AUDIO_BENCH.md`, `AUDIO_IMPL.md` | Built-in audio (cpal, FFT analyser, `carbon-audio` Layer 2 plugin). |
| `IMAGE_BENCH.md`, `IMAGE_IMPL.md` | Built-in image decoder (`carbon-image` Layer 2 plugin). |
| `TERM_BENCH.md` | Numbers for the terminal backend (`runtimes/term/`). |

## Investigations / research

| File | Question it answered |
|---|---|
| `GPU_PLAN.md` | How to add wgpu to `mini` without paying cold-start cost on UI-only apps. Five-phase plan; phase 1 + 1.5 done, rest folded into the plugin model. |
| `CLI_STARTUP.md` | Why `carbon build` cache-hit takes 367 ms (TS-via-bun) and how to get it down. Lazy-loading shipped (139 ms avg); Rust dispatcher landed later (20 ms median). |
| `TRUE_HMR.md` | The in-process HMR design — `--dev` flag, polling watcher, `__cm_hmr_reset()` JS hook, `createPersistentSignal` for state preservation. Replaced v1's kill+respawn loop. |
| `VITE_REPLACEMENT.md` | Why we swapped Vite for `bun.build + Babel` in the `mini` build pipeline. Roughly half the wallclock, slightly smaller output, no regressions. |
| `FIRST_PAINT_INVESTIGATION.md` | Sub-step measurement of the first-paint phase on Win32. `ShowWindowAsync` + skip-pre-show-paint shipped behind `#[cfg(windows)]`. |
| `SUB_1MB_SUB_100MS_RESEARCH.md` | Research on whether we can reach <1 MB binary and <100 ms cold start. Sub-1 MB reachable with trade-offs; sub-100 ms cold needs a sidecar architecture. |

## Where the current docs are

| Topic | Now lives at |
|---|---|
| The architecture overview | [`../OVERVIEW.md`](../OVERVIEW.md) |
| The four-layer rules | [`../ARCHITECTURE_RULES.md`](../ARCHITECTURE_RULES.md) |
| Build-time plugins | [`../BUILD_PLUGINS.md`](../BUILD_PLUGINS.md) |
| Native-binding patterns | [`../NATIVE_BINDINGS.md`](../NATIVE_BINDINGS.md) |
| Plugin loader | [`../PLUGIN_LOADER.md`](../PLUGIN_LOADER.md) |
| Plugin author guide | [`../PLUGIN_AUTHOR_GUIDE.md`](../PLUGIN_AUTHOR_GUIDE.md) |
| Plugin marketplace design | [`../PLUGIN_MARKETPLACE.md`](../PLUGIN_MARKETPLACE.md) |
| Benchmarks | [`../BENCHMARKS.md`](../BENCHMARKS.md) |

The supporting bench scripts (`scripts/bench-phase*.ps1`) still write into
this folder by their original paths, so don't be surprised if they appear
freshly modified — they're regenerating historical bench tables, not
publishing new canonical numbers.
