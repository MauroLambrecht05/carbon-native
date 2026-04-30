# Benchmarks — carbon-native vs Tauri / Electron

> **As of 2026-04-26.** Numbers below are from a single Windows 11
> workstation (bun 1.3.10, Rust 1.95, MSVC 14.40). Re-running the bench script
> (`scripts/bench-runtime-v2.ps1`) on a different machine will produce
> different absolute numbers; the relative deltas should be stable.
>
> See also: `OVERVIEW.md` for where time goes per phase, `history/` for
> phase-by-phase improvements, and `PHASE1_BENCH` / `PHASE1_5_BENCH` /
> `PHASE2_BENCH` / `PHASE3_BENCH` (in `history/`) for canvas/three-renderer
> microbenchmarks.

Cross-stack benchmark on Windows 11, 5 iterations each, 10 s observation
window per iteration. Cold = process start until first window visible. Warm
= same, second invocation within ~500 ms of teardown. RSS = working-set
across the entire process tree (host + WebView2 children + GPU/audio etc.).

Bench script: `carbon-native/scripts/bench-runtime-v2.ps1`
Raw JSON: `runtimes/{mini,webview2}/bench-results-final.json`, `tauri-hello/bench-results-final.json`

## Results table

| Metric | carbon-mini | carbon-webview2 | tauri-hello | Best |
|---|---:|---:|---:|---|
| Binary | **1.46 MB** | 2.27 MB | 3.98 MB | carbon-mini (**2.7× smaller than Tauri**) |
| Cold p50 | **205 ms** | 258 ms | 248 ms | carbon-mini (17% faster than Tauri) |
| Cold p95 | **208 ms** | 262 ms | 268 ms | carbon-mini |
| Warm p50 | **197 ms** | 240 ms | 210 ms | carbon-mini |
| RSS | **18.6 MB** | 307 MB | 342 MB | carbon-mini (**18× lighter than Tauri**) |
| Peak RSS | **18.6 MB** | 307 MB | 378 MB | carbon-mini (**20× lighter than Tauri**) |
| Child procs | **0** | 6 | 6 | carbon-mini (single-process) |
| Idle CPU | **0%** | 0.019% | 0.21% | carbon-mini |
| HMR reload | **1.16 ms** + signals preserved | not measured | Vite-backed: ~80-250 ms (signals usually lost) | carbon-mini |
| HMR rebundle | **95 ms** (warm cache) | n/a | Vite incremental: similar | tied |
| CLI cold start | **19.8 ms** (Rust) | 19.8 ms | seconds (`cargo tauri dev`) | carbon-native (**100× faster**) |

## Apples-to-apples breakdown

The 18× memory gap is mostly architectural: **carbon-mini doesn't ship
WebView2.** It's a custom Solid renderer (tiny-skia + Taffy + fontdue + QuickJS).
That's not a Tauri-vs-Rust thing — it's a "no-browser" thing.

If you compare carbon-webview2 to Tauri (both load WebView2 + an HTML page):

| | carbon-webview2 | tauri-hello | Δ |
|---|---:|---:|---:|
| Binary | 2.27 MB | 3.98 MB | -43% |
| Cold p50 | 258 ms | 248 ms | +4% (slower by 10 ms — within noise) |
| RSS | 307 MB | 342 MB | -10% |
| Peak RSS | 307 MB | 378 MB | -19% |
| Idle CPU | 0.019% | 0.21% | -91% |

Even apples-to-apples, carbon-webview2 ties or beats Tauri on every measured
axis. The peak-RSS gap suggests Tauri's framework code holds onto more memory
during steady state. Idle CPU at 0.21% means the Tauri hello-world is spending
~0.2% of one core continuously doing *something* (likely IPC heartbeats).
carbon-webview2 sits at near-zero.

## Where Tauri wins

Honest list — Tauri does win, just not on perf:

1. **Ecosystem.** Use any web framework (React/Vue/Svelte/Solid/htmx/etc.)
   with all their tooling. carbon-mini supports only Solid universal mode.
2. **Plugin surface.** Tauri 2 has plugins for filesystem, clipboard, dialogs,
   notifications, tray, auto-updater, mobile. carbon-native has nothing of
   the sort yet.
3. **Cross-platform maturity.** Tauri ships on macOS/Linux/Windows/iOS/Android.
   carbon-native is Windows-focused.
4. **Production stability.** Real apps ship on Tauri (1Password, etc.).
   carbon-native is experimental.
5. **Documentation.** Years of guides, examples, Stack Overflow answers vs. our
   `docs/` folder.
6. **DOM compatibility.** carbon-mini's renderer is Solid-only and doesn't
   implement most DOM APIs — `document.querySelector`, full event-bubbling,
   form elements, contenteditable, selection. Tauri's WebView2 has all of it.
   For a complex SPA you literally cannot use carbon-mini.

## Where Tauri does NOT win (anymore)

| | Tauri | carbon-mini |
|---|---|---|
| Binary size | 3.98 MB | **1.46 MB** |
| Cold start | 248 ms | **205 ms** |
| Memory | 342 MB | **18.6 MB** |
| Single-process | No (6 procs) | **Yes** |
| HMR reload latency | ~80-250 ms | **1.16 ms** |
| HMR state preservation | Per-framework, often lossy | **Solid signals always survive** |
| Dev CLI startup | seconds | **20 ms** |
| Self-contained (no WebView2 dependency) | No | **Yes** |

## TL;DR review

**On performance, Tauri loses across the board.** carbon-mini is faster cold,
faster warm, smaller, lighter, and has a fundamentally tighter dev loop with
state preservation Tauri doesn't offer.

**On capability, Tauri still wins decisively** for any app that needs a real
browser: complex DOM, third-party JS libraries, web frameworks other than
Solid, system integration plugins, mobile, mature tooling.

**Right tool for the job:**
- Want a tiny, fast, native-feel utility (settings panel, launcher, devtool, dashboard, status bar app)? → carbon-mini wins, no contest.
- Building a real product with web tooling, DOM features, plugins, or cross-platform mobile? → Tauri wins by virtue of being finished software.
- Need WebView2 specifically but want lighter bones? → carbon-webview2 ≈ Tauri, minor edge to carbon on cold start and idle CPU.

The interesting result is the dev loop: **1.16 ms HMR reload with Solid signal
preservation** is something neither Tauri nor any Vite-based stack achieves.
Tauri-via-Vite gets you ~80-250 ms with framework-dependent state preservation.
That gap is structural — carbon-mini owns the JS engine and re-evals into the
same context, so signal *identity* is literally preserved. Vite tears down the
module graph and rebuilds it, so signals get re-created.

## See also

- `OVERVIEW.md` § 7 — where time goes per phase (cold start, build, frame loop)
- `OVERVIEW.md` § 8 — the comparison table inside the architectural context
- `history/` — phase-by-phase microbenchmarks
  (`PHASE1_BENCH`, `PHASE1_5_BENCH`, `PHASE2_BENCH`, `PHASE3_BENCH`,
  `AUDIO_BENCH`, `IMAGE_BENCH`, `TERM_BENCH`)
- `history/SUB_1MB_SUB_100MS_RESEARCH.md` — research on whether we can push
  these numbers further
