# 16 — Performance baselines

This epic has one job: turn "carbon-native is fast" from a marketing line into a number you can put in a release-notes diff. It's the epic where we name what we measure, how we measure it, what we promise users, and how we keep PR-by-PR regressions from quietly eating the wins that the rest of the roadmap fights for. Today none of those things exist. The kernel paints, the CLI runs, the demo apps work — but nobody on the project can answer "what's our cold-start time on a 2020 laptop with a warm cache" with a number rather than a guess. Until we can, every "perf is fine" claim and every "perf is bad" worry on this project is vibes.

That's the gap this epic closes.

## Why this is its own epic, separate from `02-binary-size-and-cold-start/`

Two epics talk about performance and they overlap. The boundary, said plainly, is: **`02-binary-size-and-cold-start/` is about the cuts; `16-performance-baselines/` is about the measurement framework, the per-frame story, and the CI guards that keep the cuts alive.** When somebody decides to extract wgpu into a plugin, that's `02`. When somebody adds the Tracy zone that lets us *prove* the extraction shaved 24 ms off cold-start and not 6 ms or 60, that's `16`. When somebody writes the GitHub Action that fails a PR if it pushes cold-start back over 300 ms, that's `16`.

The two epics depend on each other in one direction. `02` provides the foundation: the Tracy instrumentation in `02-binary-size-and-cold-start/tracy-instrumentation.md` is the *substrate* this epic builds on. Without zones in the kernel, we have nothing to record, nothing to graph, nothing to gate against. The first thing this epic does, day zero, is consume that work. Conversely, `02`'s claims about how much each cut bought us are unverifiable until this epic exists; the file in `02` calls forward to `16` for that reason.

There's also a topical split. `02` is about the path from `execve` to first frame. `16` is about everything else: the second frame onwards, idle behaviour, scrolling, FFI roundtrips, reactive update latency, allocation rate, paint rate, frame consistency, cross-platform variance. The work shapes are different. Cold-start work tends to be one-shot wins (extract this thing, set this flag, prefault this region). Per-frame work tends to be ongoing discipline (don't regress, don't add allocations to the hot path, don't accidentally invalidate the damage cache). The CI machinery for those two kinds of work also differs: cold-start is a single number, easy to gate; per-frame is a distribution, harder to gate, requires statistical thinking.

So we keep them separate. `02` is "ship a small fast-starting binary." `16` is "and don't let anything we ship after that make it slower."

## The five v1.0 perf targets

These are the numbers carbon-native commits to publishing in v1.0 and gating in CI. They come from `carbon-ideas/production/runtime-v1/06-polish-checklist.md` ("Performance baselines"), cross-referenced against the v1.4 plan in `carbon-ideas/production/long-roadmap/01-v1.md`, and against what the `_archive/00-triage-synthesis.md` Agent G section converged on. They are not aspirational stretch numbers; they are the floor below which the project's core promises start failing.

The five (six, depending how you count) are:

1. **Cold-start under 300 ms** to first window visible, on a Ryzen 5800X / M1 / mid-tier laptop, warm cache. This is the number a user feels when they double-click the app icon. Tauri sits around 700 ms–1.2 s on the same hardware; Electron around 1.5–3 s. Sub-300 ms is "instantaneous" in human-perception terms. We have the ingredients (small binary, bytecode-not-source, lazy plugin load) — we just have to keep them.

2. **First-paint under 500 ms** from `execve` to the first non-blank frame on screen. Cold-start gets you a window; first-paint gets you something to look at. The 200 ms window between them is where bundle load, plugin registration, app entry eval, layout pass, and first paint all happen. SwiftUI on macOS is around 200 ms; Slint on Linux around 400 ms; modern Electron with v8-snapshot around 800 ms. 500 ms is a credible bar, achievable.

3. **Idle CPU under 0.5%** with the app focused, no animation, no interaction. This is the single most user-visible perf metric a desktop app has, because it determines battery life and laptop fan behaviour. Electron apps routinely sit at 5–15% idle CPU because the V8 isolate is doing GC work and the Chromium compositor is waking on every vsync; that's the worst-in-class baseline. Tauri does ~2–5% idle (better, but still wakeful). Native AppKit / WinUI / GTK apps idle at ~0–0.2%. We need to be in the native bracket. The mechanism is the window-level damage skip described in `damage-skip-and-idle.md`.

4. **Idle memory under 80 MB RSS** for the counter-app shape (a small UI with one signal and one button). This is more about shape than absolute number — the question is whether the kernel's resident set is dominated by the app or by the framework. A 1.5 MB binary that loads to 200 MB RSS is a lie; the binary size is meaningless if the runtime memory is Electron-shaped. Tauri at idle is around 100–150 MB; Electron 200–400 MB; native AppKit 30–60 MB. 80 MB puts us between native and Tauri, in the right bracket.

5. **FFI latency under 500 µs p99** for a synchronous plugin call from JS through the kernel into a plugin DLL and back. This is the per-call cost an app pays every time it talks to a plugin (clipboard read, file read, system info query). Microbenchmarks of the in-process plugin path show around 50–150 ns per call in the synthetic case; under 500 µs at the 99th percentile is enormous headroom against that floor, and is meant to catch the bad cases (tail-latency spikes, cold-cache effects, scheduler hiccups). Compare: Tauri's IPC is around 200 µs–2 ms, often crossing a process boundary; Electron's `ipcRenderer` is similar. Sub-500 µs p99 is comfortably better than either.

6. **Reactive update under 16 ms p99**, from "JS calls `setSignal`" to "the corresponding pixel changes on screen," on a 60 Hz display. This is the headline number for "how responsive does this UI feel." 16 ms is one frame; p99 means 99% of updates render within one frame, which is the threshold below which input feels instant. Above 16 ms the UI feels sticky; above 33 ms (two frames) it feels broken. The tightness here is what fine-grained reactivity (Solid + the framework layer) buys us; the question is whether we hold it under load.

Strictly that's six, not five, but item 6 is the rolled-up "frame budget" target that subsumes the others: if any of layout, paint, JS effects, or the renderer blow their slice of the 16 ms, item 6 fails. Counted as five, item 6 is the holistic measure and items 1–5 are the per-axis decompositions.

There are also numbers we *track* but don't gate on for v1.0 — bundle compilation time, HMR end-to-end latency, allocation rate per frame, scrolling consistency under stress. Those go in `what-to-measure.md` as v1.1+ track items. The gate-everything-on-day-one impulse is wrong; gating on the wrong metric burns CI budget and contributor goodwill without buying anything. We gate the five, and we expand from there as the measurement framework matures.

## Today: no measurements

This deserves its own paragraph because it's the embarrassing-but-honest starting point. As of writing, carbon-native does not measure any of the above. Not cold-start. Not first-paint. Not idle CPU. Not idle memory. Not FFI latency. Not frame budget. There's no Tracy zone in the kernel; no `criterion` benchmark for FFI; no GitHub Actions step that runs the demo apps and records numbers; no archived trace from any release. Every claim made in this roadmap about how fast something is, or how fast it could be, or how much faster a particular change would make it, is an estimate from the source material in `carbon-ideas/`, the published benchmarks of comparable projects, or generic knowledge of what tiny-skia / QuickJS / Taffy / fontdue do on modern hardware.

The estimates are educated. They're also not data. The first piece of work in this epic is to make them data, by landing the Tracy zones from `02-binary-size-and-cold-start/tracy-instrumentation.md` and using them to capture actual numbers for the five targets. That's day one. From there, each subsequent piece of work in this epic — the per-frame instrumentation, the damage-skip implementation, the compile-time flattening, the CI guards — depends on having data to compare against.

Until those zones land, this epic is mostly planning documents. Don't mistake the planning for the work.

## What's in this epic

The files, roughly in the order you should read them once Tracy is up:

`what-to-measure.md` is the exhaustive catalog. Cold-start broken into its phases, first-paint broken into its phases, idle/active CPU, idle/active memory, FFI latency, reactive update latency, allocation rate, paint rate, scrolling consistency, layout consistency, bundle compilation time, HMR latency, plugin load time, snapshot test runtime. For each, what it measures, how it's defined precisely (so we don't regress on the definition under cover), what tools produce it, what the v1.0 target is (if any), what the v1.1+ track is. It's deliberately long because "what we measure" is the load-bearing definition that everything else in this epic stands on.

`tracy-zones.md` is the partner to `02-binary-size-and-cold-start/tracy-instrumentation.md`. The `02` file is about *adding* the zones; this file is about *using* them. Per-feature investigation patterns. Regression diffing across PRs. Scenario captures archived per release so we can answer "did v1.0 -> v1.1 actually get faster?" with a comparison rather than a claim. The two files cross-reference; reading them together is the right way to understand the Tracy story end-to-end.

`damage-skip-and-idle.md` is the feature brief for the single highest-leverage idle-perf change. Window-level damage skip — if no signal changed, paint nothing, sleep until input or vsync — collapses an idle frame from ~5 ms of work to 0 ms of work. On a battery-constrained laptop that's a 20–40% improvement in idle UI battery life, and it's a small change. This is P0. The file lays out why, what it interacts with, what it doesn't (subtree damage tracking and cached pixmaps live in `07-renderer/damage-tracking.md`).

`compile-time-flattening.md` is the feature brief for what the source-material triage flagged as the single highest-leverage item not yet specified concretely. A Babel pass detects `<Canvas>` regions and lifted JSX subtrees that depend only on constants and static signals; emits them as `&'static [DrawOp]` arrays in the bundle, which the kernel composes directly without the Solid → effect → render pipeline running per frame. A subtree pixmap LRU cache layers on top: a static sidebar painted three frames ago is reused as a pixmap rather than re-rasterized. Together these collapse the chrome-heavy app's per-frame paint cost by 50–90% on idle interaction. This is the single largest unlocked perf win on the runway.

`ci-guards.md` is the feature brief for the v1.0 CI gates. PR fails if any tracked metric regresses by more than 10%. `cargo bloat` integrated for binary-size composition diffs. Tracy archives diffed across PRs (in v1.1+; for v1.0 we gate on summary numbers, not full traces). The mechanics: which runner, which app, which scenario, how to handle CI variance, what to do when the variance signal is louder than the regression signal.

## What's deliberately not in this epic

A few topics that look perf-shaped but live elsewhere.

The cold-start *cuts themselves* (extracting wgpu, dropping tokio, mimalloc swap, prefaulting, allocator choice, compiler flags) are `02-binary-size-and-cold-start/`. This epic measures the cuts; it doesn't make them.

Damage tracking *implementation* (subtree-level dirty rects, cached pixmaps, hierarchical invalidation flags) is `07-renderer/damage-tracking.md`. This epic owns the *case* for damage tracking — the idle CPU number, the per-frame work breakdown — but the renderer-side mechanism is the renderer epic's bag.

Reactive scheduler implementation (lanes, generation counters, per-vsync drain, MPSC inboxes) is `08-framework-layer/`. This epic owns the *budget* — under 16 ms p99, JS effects under 30% of frame — but the scheduler is the framework epic's design space.

Build-pipeline performance (Babel pass time, Bun.build wall-clock, bytecode compile cost, HMR signaling latency) is `05-build-pipeline/`. We track those numbers because they affect developer-perceived speed, but the work to improve them lives there.

Devtools work (the inspector, the frame timeline view, the reactivity graph view) is `10-devtools-and-testing/`. This epic produces the data those tools display; it does not build the tools.

Test-runner performance (Vitest snapshot test runtime, golden-image diff cost) is `10-devtools-and-testing/`.

If you're looking for the place where a particular perf concern lives and it's not here, check the cross-references in this README first; if it's still unclear, the answer is probably "in the epic that owns the implementation, with this epic owning the measurement of it."

## Reading order

Start with `what-to-measure.md`. It's the foundation. Without a clear definition of each metric, the other files don't sit on solid ground.

Then `tracy-zones.md`, which describes how the zones from `02-binary-size-and-cold-start/tracy-instrumentation.md` actually get used day-to-day.

Then `ci-guards.md`, which describes how the metrics get enforced in PR review.

The two implementation feature briefs (`damage-skip-and-idle.md` and `compile-time-flattening.md`) you can read in either order; they're independent. `damage-skip-and-idle.md` is smaller-scope and lands first; `compile-time-flattening.md` is bigger-scope and lands later (probably v1.1, with the Babel infrastructure piggybacking on `05-build-pipeline/`).

## Status snapshot

Today: no measurements. Tracy zones don't exist yet. No `criterion` benchmarks. No CI guards. No archived release traces. Five v1.0 perf targets named in this README and in `carbon-ideas/production/runtime-v1/06-polish-checklist.md`, but unverified against actual numbers on actual hardware.

Lit fuse: Tracy zones land first (`02-binary-size-and-cold-start/tracy-instrumentation.md`, P0). With those, we can capture cold-start numbers and find out whether 300 ms is comfortable headroom or a stretch. With per-frame zones, we can capture idle CPU and find out whether 0.5% is achievable without damage-skip or whether damage-skip is a v1.0 blocker. From those two captures, the prioritisation of everything else falls out.

The order of operations: zones → captures → gaps → fixes → CI guards. We're at step zero. Step one (zones) is on the schedule for `02`. The rest is this epic.

## What v1.0 success looks like for this epic

A v1.0 carbon-native release is accompanied by a published numbers page (or release-notes block) that says: cold-start X ms (target <300, on hardware Y), first-paint X ms (target <500), idle CPU X% (target <0.5), idle memory X MB (target <80), FFI X µs p99 (target <500), reactive update X ms p99 (target <16). Those numbers are reproducible from the v1.0 source on a fixed CI runner. The CI gate is in place: a PR that pushes any of those numbers more than 10% in the wrong direction fails. Tracy traces of three canonical scenarios (counter-app cold-start, kitchen idle, kitchen scrolling) are archived alongside the release tag. The previous release's traces are diffed against the current release's, and the diff is summarised in the release notes ("cold-start improved 12 ms; idle CPU unchanged; FFI p99 regressed 8% — under threshold").

That's the bar. If we hit it, the perf story moves from "we believe carbon-native is fast" to "we publish the numbers and gate them." That's a meaningful credibility step. Without it, the architectural choices in `02` don't compound — they erode under the steady drift of unmeasured changes.

## Open sub-questions

1. **What hardware is the canonical CI runner?** GitHub-hosted runners rotate. Self-hosted runners are stable but cost money and ops time. Do we pin to a specific GitHub-hosted SKU and accept the variance? Run on three runners and use the median? The triage notes call this out (`v1.4` risk register: "Performance baselines run on hardware that rotates"). It's not v1.0-blocking, but it's a known wrinkle.

2. **What's the canonical app for each metric?** Cold-start measured on `counter-app` (small, simple) or on `kitchen` (large, realistic)? Idle CPU on `counter-app` (clean signal) or `system-info-app` (worst case)? The choice affects the numbers significantly. Convention should be "smallest representative app for first-paint and idle, largest representative app for active-load metrics."

3. **What threshold makes a regression "real"?** 10% is the working answer, picked because it's bigger than typical CI variance and small enough to catch real drift. But 10% on a 100 ms cold-start is 10 ms; 10% on a 50 ns FFI call is 5 ns. Per-metric thresholds might be more honest. Pick when we have variance data.

4. **Do we publish the numbers externally?** v1.4 in the source material says yes ("Public benchmark page"). For v1.0, conservative: publish in release notes. v1.1+: a permanent benchmarks page that updates per release. The risk of public numbers is that they invite cherry-picked comparisons; the benefit is that they're a credibility moat against frameworks that don't publish.

5. **How do we measure things that aren't deterministic?** FFI p99 on a single CI run is noisy. Running 1000 iterations and taking the p99 is more stable but adds CI time. The trade-off is real and the answer is "fixed iteration count plus median-of-three runs," but the specific numbers want tuning against actual variance.

These don't block any near-term work. They're noted so that when the work starts, the questions are visible.
