# What to measure

This is the catalog. It enumerates every performance metric carbon-native cares about, defines each one precisely enough that two people can't legitimately disagree about whether a number is good, names the tool that produces it, and assigns it to a tier — v1.0 gated, v1.0 tracked, v1.1+ tracked, deferred. The catalog is deliberately exhaustive because the most common failure mode of perf programs is "we measured the easy thing and the hard thing rotted in the corner." If a metric isn't in this file, we are not promising anything about it.

The five gated targets — cold-start <300 ms, first-paint <500 ms, idle CPU <0.5%, idle memory <80 MB RSS, FFI <500 µs p99, reactive update <16 ms p99 — are stated in the README and re-stated below in their definitional form. They are the ones a PR fails on. Everything else is reported but not gated, and a few things are deferred to v1.1+ entirely.

## Cold-start, decomposed

Cold-start is "the elapsed wall-clock time from the OS-level process-creation event to the first window appearing on screen." The OS-level event is `execve` on Linux, `posix_spawn` on macOS, `CreateProcessW` on Windows. The "first window on screen" event is when the OS compositor stops drawing the parent application's pixels in that rectangle and starts drawing ours. Window-visible is *before* first-paint; the window can be visible-but-blank for tens to hundreds of milliseconds while the app initialises. The two are separate metrics.

Cold-start decomposes into phases. The Tracy zones in `02-binary-size-and-cold-start/tracy-instrumentation.md` are designed to break it down, and the categories are:

- **Process create + dyld + runtime init.** The OS loads the binary, resolves dynamic libraries (on macOS that's all libsystem.B.dylib; on Linux glibc; on Windows kernel32, ntdll, the Universal CRT). The Rust runtime initialises (panic handlers, `std::env` setup, allocator init if mimalloc is in play). Typical: 5–30 ms depending on binary size and OS. Smaller binary -> faster, which is why `02` and `16` are entangled.
- **Argument parse + carbon.toml load.** Read `carbon.toml`, parse it, validate against schema, resolve plugin paths, check ABI versions. Today: a single TOML file is sub-millisecond, but the schema validation and plugin-path resolution can take longer if the project is large. Target: under 5 ms.
- **tao window create.** Open the OS window. tao calls `CreateWindowExW` on Windows, `[NSWindow alloc]` on macOS, `xdg_surface_create` (or X11 equivalent) on Linux. Typical: 5–15 ms. Mostly OS-bound; not much we can optimise.
- **rquickjs context init.** Create the QuickJS runtime, set up the host bindings, register native functions. Today this is around 20–40 ms; QuickJS itself is fast but registering the carbon-native host surface (signals, effects, plugin command dispatch) adds work.
- **Bundle load.** Memory-map the `.qbc.zst` file, decompress LZ4 (we ship LZ4-compressed bytecode despite the `.zst` extension; that's a naming wart we'll fix), hand the bytecode to QuickJS for deserialisation. Bytecode-not-source is the win here: parse-free load, single deserialisation pass. Target: under 10 ms for a 200-file project.
- **Plugin register.** Walk the plugins enumerated in `carbon.toml`, `dlopen` (or `LoadLibrary`) each one, call its `carbon_plugin_entry`, register its commands and capabilities. Per-plugin cost: 1–5 ms; with the four reference plugins, total around 4–20 ms.
- **App entry eval.** Run the bundle's top-level code: createSignal, createEffect, mount the JSX root. Time depends entirely on the app; for `counter-app` it's a few milliseconds, for `kitchen` it's tens of milliseconds.
- **First layout pass.** Taffy walks the JSX tree, computes sizes and positions for everything visible.
- **First paint.** tiny-skia composes the laid-out boxes into a pixmap; softbuffer presents it to the OS surface.

The sum is "cold-start to first-paint." The sum minus the last two phases ("first layout" + "first paint") is "cold-start to window visible," which is the gated number. The split matters because window visible is what the user feels; first paint is what the user sees. Both numbers are tracked; the v1.0 gate is on window-visible (the <300 ms target).

The decomposition matters because it tells us where to invest. Today none of those phases are measured; whether the dominant cost is `dyld + runtime init` (which we can't fix without making the binary smaller — i.e., `02`) or `rquickjs context init` (which we can fix with snapshot serialisation) or `bundle load` (which we can fix with prefaulting) is unknown. Day-one Tracy work answers this.

## First-paint, separately

First-paint is "the elapsed wall-clock time from window-visible to the first non-blank pixel of *our content* on the screen." The 200 ms window between cold-start (window-visible) and first-paint is where the app entry runs, layout happens, and the first frame composes. Sub-500 ms first-paint means the user sees content within half a second of the icon being clicked. Above 500 ms the perception is "loading"; we don't want loading.

The two phases inside first-paint that aren't in cold-start — the first layout and the first paint — are measured independently. First layout for `counter-app` is sub-millisecond; for `kitchen` (~200 nodes) it's a few milliseconds; for an imagined 10k-node app it's the 12 ms bracket from the layout cost benchmarks in `carbon-ideas/features/performance/08-layout.md`. First paint for `counter-app` is a millisecond or two; for `kitchen` a handful of milliseconds. tiny-skia's fill rate is the load-bearing constraint here.

The reason to track first-paint separately rather than rolling it into cold-start is diagnostic. If cold-start regresses by 50 ms but first-paint regresses by 0 ms, we know the regression is in the runtime-init / bundle-load / plugin-register block. If both regress by 50 ms, the regression is somewhere shared (allocator, build flags, kernel resident set growing). The split keeps regressions localizable.

## Idle CPU

Idle CPU is "the percentage of CPU time the app process consumes when the window is focused, no animation is running, and no user input has happened in the last 5 seconds." The 5-second quiescence is so we don't catch settling effects from a recent interaction.

Measured by sampling the OS process-CPU counter (Linux: `/proc/<pid>/stat`; macOS: `task_info` / `proc_pidinfo`; Windows: `GetProcessTimes`) over a 30-second window once the quiescence condition is met. The number reported is total CPU divided by wall-clock divided by core count, expressed as a percentage of one core. (So an app that uses 50 ms of CPU per second on a 4-core machine reports 5%, not 1.25%.)

The target — under 0.5% — translates to under 5 ms of CPU per second on a single-core basis. That's roughly "wake up at vsync once a second to check, do nothing, sleep again." Above 0.5% the app is doing per-frame or per-event work it shouldn't be. The two known sources of idle wakefulness are (a) the reactive scheduler running effects on every vsync regardless of whether anything changed, and (b) the renderer painting unchanged frames. Damage skip kills (b); per-vsync drain with a no-changes short-circuit kills (a). See `damage-skip-and-idle.md`.

There's a related metric — *idle wake count*, the number of times the process is scheduled per second — which is a better signal on macOS and Windows than CPU percent (because CPU percent at 0.1% is in the noise floor of OS sampling, but wake count is a clean integer). On macOS, `taskinfo` exposes it; on Windows, ETW provides it via the CPU/Thread events. We track wake count alongside CPU percent for v1.1+ once the OS-specific tooling is wired up. For v1.0 we gate on CPU percent only.

## Active CPU under load

Counterpart to idle CPU. "The percentage of CPU time the app process consumes during a defined active scenario." Active scenarios are scripted: scrolling a 1000-row list at 1000 px/s, animating a transform-based element through a 60-frame transition, typing a paragraph into a text input, opening and closing a modal. Each scenario has a target.

Active CPU isn't a single number; it's a per-scenario tuple. The v1.0 commitment is to *publish* the numbers for each scenario (so reviewers can compare) without gating each one separately. The gate, where it exists, is on consistency — frame-to-frame variance during scrolling, which we'll come back to in the scrolling section below.

## Idle memory (RSS)

Idle memory is "the resident set size of the app process after first-paint, after a 10-second quiescence, with the window focused." RSS is the right number (not virtual size, not commit size); it's what the OS will charge against the laptop's physical RAM and what the user feels as "this app uses 80 MB."

Measured by `/proc/<pid>/status`'s `VmRSS` on Linux, `task_info` on macOS, `GetProcessMemoryInfo` on Windows. The 10-second quiescence is to let any post-init memory churn settle (deferred plugin loads, cache warm-ups, etc.).

Target is under 80 MB for the counter-app shape (which is small enough that the runtime dominates and the app contribution is negligible). This is meant to catch (a) leaks (RSS growing over time when the UI is idle), (b) bloated initialisation (the kernel resident set being huge regardless of app), and (c) plugin-side leaks (a plugin allocating per-tick).

There's an active-memory counterpart — peak RSS during the kitchen-sink stress test — which we track but don't gate v1.0. v1.0 commitment is the idle number.

## FFI latency

FFI latency is "the elapsed time from a JS-side `plugin.command(args)` call to the resolution of the returned promise, with the plugin command being a no-op echo (returns its input as output)." The no-op echo isolates the FFI cost from any per-command work the plugin does.

Measured by a microbenchmark in `criterion.rs` that loops the call millions of times, measures wall-clock per-call, computes the distribution, reports p50, p90, p99. The v1.0 gated number is p99 under 500 µs.

The components of FFI latency are: JS bytecode dispatch to `__plugin_call`, host-side plugin lookup (integer index), arg serialization (today via the rquickjs ⟷ Rust adapter), plugin DLL call (single direct function call, no thunk), arg deserialization on the plugin side, the no-op echo, the reverse trip. Microbenchmarks of the path say 50–150 ns per call uncontended; the 500 µs p99 ceiling is meant to catch the tail-latency cases (preempted by the scheduler at the wrong moment, cold-cache effects, GC pauses if any).

If FFI p99 is genuinely over 500 µs in real apps, something is wrong — the integer-handle-table check is around 1 ns, the plugin call is one branch, the arg adapter is the costly bit but bounded. p99 over 500 µs would mean the JS engine is GC'ing on the hot path or the scheduler is preempting; both are diagnosable.

The gate is on the in-process plugin path. The subprocess plugin path (v1.5+, see `03-plugin-system/`) is a separate metric with a separate target (around 5 ms p99 in Tauri-equivalent territory).

## Reactive update latency

Reactive update latency is "the elapsed time from a JS-side `setSignal(value)` call to the first frame on which the corresponding pixel change is visible on screen, on a 60 Hz display." The "corresponding pixel change" is detected by a screenshot diff or by a deterministic single-pixel test pattern.

Measured by an instrumented test harness that scripts the signal write, captures the post-write timestamp, watches for the screen update via OS-level frame-callback APIs, captures the visible-pixel timestamp, computes the delta. Run thousands of times; report distribution.

The gate is p99 under 16 ms. The path being measured is: signal write → scheduler dirty-set entry → vsync fires → drain → effect runs → JSX update → layout pass on the changed subtree → paint pass on the dirty rect → softbuffer present → OS compositor schedules → display refresh.

Above 16 ms the user feels the UI as sticky on a 60 Hz display. On 144 Hz the budget is tighter (6.9 ms), but we don't gate the 144 Hz number for v1.0; it's a track item.

A subtle point about this metric: it's intrinsically tied to the display refresh rate, because the worst case is "you wrote the signal 1 ms after vsync; you wait 15.6 ms for the next vsync; you render in 0.4 ms; total 16 ms." That worst case is unavoidable on FIFO presentation. The metric should be interpreted as "how close does the framework let you get to the unavoidable vsync wait, with negligible additional latency on top." Sub-16 ms p99 is achievable on FIFO if the per-frame work is fast enough; that's what damage-skip + per-vsync drain buy us.

## Allocation rate per frame

Allocation rate is "the number of heap allocations per frame in the kernel during steady-state idle and during active scenarios." Measured via `dhat` or via mimalloc's allocation stats hooks (mimalloc exposes per-thread alloc counters that can be read at frame boundaries).

The target — soft, not gated for v1.0 — is **zero allocations on the steady-state idle path** (when damage skip is short-circuiting paint work) and **bounded allocations during active scenarios** (no growth, no per-frame leaks). The point is to catch the failure mode where a per-frame `Vec::new()` or per-frame `String::from(...)` sneaks into the hot path; those individually are 50 ns, but five of them is one missed frame.

The carbon-ideas analysis (`07-reactivity-and-scheduling.md§Avoiding allocations in the scheduler`) explicitly calls this out: "A single allocation in the per-frame scheduler can be a 50ns spike; 50 of them is one missed frame." It's a v1.1+ tracked metric, not a gate, but it's prominent enough that we report it in release notes.

## Paint rate (fill rate effective)

Paint rate is "the throughput of tiny-skia in pixels per second, measured by painting a known-size pixmap repeatedly and timing it." Synthetic. Independent of app shape.

We track this because tiny-skia upgrades happen periodically and we want to know if a tiny-skia version bump regresses fill rate. The number is reported alongside the tiny-skia version in the release notes.

Target: 200–400 MB/s on modern x86 (which tiny-skia hits comfortably) and 150–300 MB/s on aarch64. Below those numbers, something is wrong — either tiny-skia regressed or our build flags lost SIMD.

## Scrolling consistency

Scrolling consistency is "the per-frame variance in frame time during a scripted 1000-row list scroll at 1000 px/s." Measured by recording every frame's wall-clock duration over the scroll, computing the variance and the maximum.

The target — **no frame over 16 ms during the scroll** on a 60 Hz display, with variance such that 99% of frames are within 4 ms of the median — is the canonical "does this app feel smooth or janky" test. A scroll where median frame time is 4 ms but one frame in fifty is 25 ms feels worse than a scroll where every frame is 12 ms; users perceive variance, not means.

Variance is the dominant signal here. v1.0 commitment: report the variance number; gate on "no frame over 16 ms" but with a 1% tolerance (i.e., 99% of frames under 16 ms is the gate). v1.1+: tighter gates, more scenarios.

## Layout consistency

Layout consistency is "the per-frame variance in layout-pass time during a scripted resize from 800x600 to 1920x1080 over 60 frames." Measured similarly to scrolling — every frame's layout phase timing recorded.

Tracked, not gated, for v1.0. The reason to track it: layout invalidation cascades on resize (every node's constraint changes), and the layout cache from `08-layout.md` doesn't help when the constraint itself is dirty. If layout time spikes during resize and stays spiked, we have a layout-cache bug.

## Bundle compilation time

Bundle compilation time is "the wall-clock time for `carbon build` on a 200-file project, cold (no cache) and warm (full cache hit on every file)." Measured by the build pipeline itself, reported per build.

The targets — cold under 5 s, warm under 100 ms — come from `01-cli/dev-loop.md`. They're tracked in release notes; the gate is on cold time only (warm time is more sensitive to runner-local FS speed).

## HMR end-to-end latency

HMR latency is "the wall-clock time from a file save in the editor to the visible change on screen, in `carbon dev` mode." Includes file-watch debounce, build pipeline, reload signal, kernel re-eval, repaint.

Target — 250 ms end-to-end (`01-cli/dev-loop.md`) — is tracked. Gating is more nuanced because HMR latency is a developer-feel metric, not a user-facing one; if it regresses 30% we want to know but we don't necessarily want to fail the PR (developers can wait an extra 60 ms). Likely v1.1+ gating, after we have variance data.

## Plugin load time

Plugin load time is "the wall-clock time from `LoadLibrary` to the plugin's commands being callable." Per-plugin, reported in release notes.

Tracked, not gated. The number is dominated by the OS's library-load cost (which we don't control) plus the plugin's own initialisation (which we don't control either). If a plugin author writes a slow-init plugin, that's their concern. We track this so the *kernel-side* plugin-registration overhead is visible; if we ever regress the four-line dispatcher to ten lines, the plugin load time number will catch it.

## Snapshot test runtime

Snapshot test runtime is "the wall-clock time for the snapshot test suite (golden-image comparisons via SSIM) to run end-to-end." Tracked.

This matters because snapshot tests are the load-bearing correctness check for the renderer (`07-renderer/headless-and-snapshot-tests.md`), and if they take 5 minutes to run, contributors will skip them locally. Sub-30-second target on the median project. Tracked, not gated.

## What we deliberately don't measure

A few things look perf-shaped but aren't worth measuring at this stage:

- **CPU IPC count, branch miss rate, cache miss rate.** These are diagnostic counters from `perf stat` (Linux) / Instruments (macOS) / Windows Performance Recorder (Windows). They're useful when investigating a specific regression but not as ongoing tracked metrics. Run them when something's slow; don't burn CI time on them.
- **GPU metrics.** We have no kernel-side GPU pipeline. The `<Canvas>` plugin has wgpu, but its perf is the plugin's concern. (When the canvas plugin lands, it grows its own perf doc.)
- **Network latency.** Plugins do networking; the kernel doesn't. Network-perf concerns belong to the relevant plugin (carbon-net, carbon-fetch, carbon-updater).
- **Disk IO latency.** Same. Plugins do disk; kernel does mmap of the bundle (which is a one-time cost, not an ongoing one).
- **Microbenchmarks of internal data structures.** SignalSlab access time, EffectId hash-map lookup time, etc. These are real numbers but they're load-bearing for FFI latency and reactive update latency, which roll them up. Measure them when investigating a regression in the rolled-up metric; don't gate on them individually.

## Tier summary

| Tier | Metrics |
|---|---|
| **v1.0 gated (CI fails on >10% regression)** | Cold-start to window visible, first-paint, idle CPU %, idle memory RSS, FFI p99, reactive update p99 |
| **v1.0 tracked (reported, not gated)** | Cold-start phase breakdown, scrolling consistency, layout consistency, bundle compilation cold time, allocation rate per frame |
| **v1.1+ tracked** | Active CPU per scenario, paint rate (fill rate), idle wake count, plugin load time, snapshot test runtime, HMR latency |
| **v1.1+ gated** | Bundle compilation cold time (currently tracked), HMR latency, scrolling consistency variance |
| **Deferred** | GPU metrics, network latency, disk IO latency, microbenchmarks of internal data structures |

This split is the v1.0 commitment. It will evolve; the deferred items can move up as the measurement framework matures. The point of writing it down is so that "we don't measure that" is an explicit choice, not a quiet oversight.

## Open sub-questions

1. **Are p99 latencies stable enough to gate on?** p99 has a higher inherent variance than p50; gating on p99 means a flaky CI run (one outlier in 100 captures) can fail an unrelated PR. The mitigation is "run more iterations until variance is acceptable," but that costs CI time. p95 is more stable but less useful as a tail-latency signal. Probably ship with p99 for FFI (where it's well-bounded) and p95 for reactive update (where it's tail-driven by the vsync wait). Worth revisiting once we have variance data.

2. **Should we track power consumption directly?** Battery life on a laptop is the user-visible consequence of idle CPU + wake count + GPU work. There are tools (Intel Power Gadget, macOS `powermetrics`, Windows ETW power events) that read it directly. Sticking to CPU% as the proxy is simpler and good enough for v1.0; direct power measurement is v1.1+ if we have a use case.

3. **What about per-OS variance?** Cold-start on Linux vs macOS vs Windows differs by tens of milliseconds for reasons unrelated to our code (dyld vs ld.so vs the Windows loader, page cache behaviour, antivirus on Windows). Do we publish per-OS numbers separately? Likely yes, with the caveat that comparing cross-OS is misleading. The gate should be per-OS: a regression on Linux fails the Linux job, not the macOS one.

4. **Does the gate fire on absolute thresholds or on regressions only?** The v1.0 design is "fail if cold-start exceeds 300 ms OR if it regressed more than 10%." The double-condition is correct: we shouldn't accept a regression even if we're under threshold (that erodes the budget over time), but we also shouldn't pretend a passing PR with cold-start at 295 ms is the same as one at 295 ms ten releases later. Track absolute thresholds *and* per-PR deltas.

5. **What's the unit for "frame" in scrolling consistency?** A 60 Hz display has 16.67 ms frames; a 144 Hz display has 6.94 ms frames. Do we measure scrolling at 60 Hz on the CI runner (which is what most apps run on) or at the display's actual rate? Convention should be "60 Hz simulated, regardless of display rate," because the measurement is reproducible. Real users at 144 Hz get a tighter budget but see the same consistency — variance is rate-agnostic.

These are mechanics questions, not design questions. They settle once we have numbers from the first Tracy captures. None of them blocks the rest of the epic.
