# Tracy zones — using them

This file is the partner to `02-binary-size-and-cold-start/tracy-instrumentation.md`. Read that first. The instrumentation file is the *foundation* — it describes what zones get added to the kernel, behind what feature flag, at what level of overhead, and what initial questions they answer day one. This file describes how those zones get *used* across the life of the project: how perf investigations actually run, how regressions get diffed, how scenario captures get archived per release so a v1.2 numbers page can credibly compare against v1.1.

The two-file split exists because adding the instrumentation is a one-time job (a couple of person-weeks at the outside) and using the instrumentation is a forever job. Conflating them produces a doc where neither half is well-served.

## What we get from Tracy, in plain language

Tracy captures a frame-aligned trace of zones (named time intervals), the call stack at each zone boundary, and per-thread timelines. The output is a binary trace file that the Tracy GUI loads and renders as a flame chart — but it's also queryable from a small headless library (`tracy-client`'s capture-side bindings, plus `tracy-import` for parsing archives). The capture format is stable; traces from yesterday can be opened by tomorrow's Tracy.

The key properties for ongoing perf work:

- **Zone overhead is around 30 ns per begin/end pair.** That's small enough to leave instrumentation in for "perf builds" of the kernel — not release builds (we ship without Tracy), but anything we capture against gets the full instrumentation suite. There's no "perf build vs profiling build" distinction in the normal sense; one set of zones, one feature flag, on or off.
- **Frame marks let us slice the trace by frame.** Zones inside frame N are grouped; per-frame metrics (max time, mean time, work distribution) are computed easily. This is what makes Tracy a UI-app profiler rather than a generic one.
- **Capture is push-based.** The kernel pushes trace data to a Tracy capture client (separate process, GUI or headless) over TCP/UDP, or directly to a file. We can capture on a CI runner without a graphical session.
- **Captures are diffable.** Two captures of the same scenario can be compared zone-by-zone. "v1.0 cold-start: rquickjs context init was 24 ms; v1.1 cold-start: rquickjs context init is 18 ms; saved 6 ms in this phase, all wins explained." This is the load-bearing property for ongoing regression work.

The other property worth naming: Tracy is a Rust ecosystem tool. It plays well with the kernel; it does not play well with our JS layer. We can't add zones inside QuickJS bytecode. The zones are at the host boundary — at the points where JS calls into Rust, or where Rust calls back into JS. That's enough for the scheduler / layout / paint story; it's not enough for "where in the JS bundle is the time going." For JS-side perf, we'd need a separate story (likely the bytecode interpreter's own counters, or `--inspect` integration with a frame profiler in the devtools epic).

## How a perf investigation actually runs

Concrete walkthrough. Suppose someone reports "kitchen feels janky when scrolling the long-list-demo." The investigation sequence is:

1. **Reproduce the scenario.** Build the kernel with `cargo build --release --features tracy`. Run the kitchen demo. Reproduce the scroll. The scenario is reproducible because we can script the input via `carbon dev --replay <input.json>` or manually if no recording exists.

2. **Capture a trace during the bad scenario.** Start the Tracy capture GUI, attach to the running kernel (it auto-discovers on localhost), reproduce the scroll, stop the capture. The result is a `.tracy` file, typically 10–50 MB for a 10-second capture.

3. **Look at the per-frame timeline.** Tracy's main view shows every frame as a vertical column of zones. The frames where the user feels jank stand out — they're the ones taller than 16 ms. Zoom into one. The zone breakdown tells you where the time went.

4. **Compare against a known-good baseline.** Open a previously-archived "good" trace of the same scenario (we keep these per release, see below). Tracy supports side-by-side comparison: "in v1.0, layout took 4 ms; in v1.1, layout takes 11 ms; the regression is in layout." Now we know which subsystem to dig into.

5. **Drill into the regression zone.** If layout is the culprit, the next question is "what node count? what cache hit rate?" Tracy zones can carry *plot points* (small numeric values per frame) that we can use for "Taffy node count" or "layout-cache hit ratio." Add those to the zones if they aren't already there.

6. **Form a hypothesis, test it.** Comment out a recent change, rerun the capture, see if the zone shrinks. Bisect through git if needed; Tracy captures are cheap enough to run every commit on a 5-commit bisect.

That sequence is the day-to-day of perf work. It costs nothing if Tracy is wired in and zones are disciplined. It costs everything if zones are missing — every investigation reverts to "guess where the slowness is, run the app once, decide it feels faster, ship."

## Per-feature investigation patterns

Specific common questions have established answers.

**"Did this PR make cold-start slower?"** Capture cold-start traces before and after the PR. Diff the cold-start phase zones (init, dyld, bundle load, plugin register, app entry, first paint). Each zone's delta is a per-component contribution to the regression. If the regression is in dyld, the binary got bigger (cross-check `cargo bloat`). If it's in bundle load, the bundle got bigger or the LZ4 path regressed. If it's in plugin register, a plugin got slower. The zone breakdown localises the work.

**"Where does the per-frame budget go on the median frame?"** Capture a 30-second trace of the kitchen idle scenario. Compute the per-zone median across all captured frames. The breakdown is canonical: input dispatch, JS effects, layout, paint, damage compose, present. Each median tells us the "typical frame" cost. Comparing across releases tells us where we lost or gained ground.

**"Why does this one frame in fifty take 30 ms?"** This is the variance question. Tracy shows every frame, including the outliers. Zoom into the bad frame; the long zone is the culprit. Common patterns: GC pause (rquickjs full-collect), lock contention (a plugin thread holding a lock the UI needs), allocator churn (mimalloc reclamation hitting a worst case), OS scheduler preemption (no in-process diagnosis; cross-check OS scheduler logs). Each has a different fix; Tracy localises.

**"Did the damage-skip change actually do what we thought?"** Capture an idle scenario before and after damage-skip. The "paint" zone before should be present every frame at 5 ms; after, it should be absent on frames where damage-skip fires. Visually obvious in Tracy.

**"How much did the mimalloc swap save?"** Capture a busy scenario (kitchen scrolling, say) before and after the mimalloc swap. Compare the per-frame total. If mimalloc helped, it's distributed across all the work — every alloc-heavy zone shrinks a percent or two, the sum is the net win. If mimalloc didn't help, allocation isn't the bottleneck (which is itself useful to know).

These are the perf-question shapes we run into in practice. Each has an answer in Tracy. None has an answer without it.

## Regression diffing across PRs

This is the load-bearing CI workflow that turns Tracy from "investigation tool" into "ongoing guard." See `ci-guards.md` for the full mechanics; here we cover the Tracy-side story.

Per PR, in CI:

1. Build the kernel with `--features tracy`.
2. Run a fixed scenario (cold-start of counter-app) under the kernel; capture the trace to a file.
3. Run the same fixed scenario under the kernel built from the merge-base of the PR (the previous "main" head); capture that trace too.
4. Diff the two traces zone-by-zone. Compute per-zone deltas. Roll up to the headline metrics (cold-start total, first-paint total, FFI p99 from a synthetic loop).
5. If any of the gated metrics regressed by more than 10%, fail the PR. If any regressed by less than 10% but the diff is meaningful, post a comment with the breakdown ("cold-start went from 245 ms to 261 ms, +6.5%, mostly in 'init: rquickjs context'").

The capture-and-diff loop runs in under a minute (cold-start capture is a few seconds; the kitchen scenario is 10 seconds; diffing is sub-second). It's cheap enough to run on every PR.

The mechanism that makes this work is `tracy-import` (the headless capture parser), which reads `.tracy` files programmatically and exposes per-zone aggregates. We write a small CI helper in Rust that calls `tracy-import` on two files and produces a JSON diff. The CI Action consumes the JSON, decides pass/fail, posts the comment.

Variance is the wrinkle. CI-runner variance on cold-start is typically 5–10%. A 10% regression threshold lives uncomfortably close to that variance floor. Mitigations:

- Run each capture three times; report the median. Eats CI time (multiplies capture time by 3) but shrinks variance. We probably do this for v1.0.
- Run on a self-hosted runner with stable hardware and no co-tenancy. Eats ops time and money. v1.1+ if needed.
- Use a distribution-comparison test (Welch's t-test or similar) rather than a single-number threshold. Statistically more honest, harder to interpret in PR review. v1.1+.

For v1.0: median-of-three on a GitHub-hosted runner with a documented SKU (latest-large or similar), with a 10% threshold. Acceptable false-positive rate is "a couple of PRs a quarter that need a re-run." Acceptable false-negative rate is "we miss small regressions but catch every >10% regression."

## Scenario captures archived per release

This is the longitudinal story. We don't just compare PR-to-PR; we compare release-to-release, so the v1.x development cycle has a defensible "we got faster, here are the numbers" claim at GA.

Per release tag (v1.0.0, v1.1.0, v1.2.0, etc.), we capture three canonical scenarios:

1. **Counter-app cold-start.** Smallest representative app, dominant signal is kernel + framework overhead.
2. **Kitchen idle.** Larger app, settled into idle state for 30 seconds, dominant signal is reactive scheduler + damage skip + per-vsync wakefulness.
3. **Kitchen scrolling.** Same app, scripted scroll of the long-list demo, dominant signal is layout + paint + scheduler under load.

Each capture is run three times on the canonical CI runner; median traces are kept, mean traces are kept, all three runs are kept (so we can rerun analysis later). Total per release: 9 traces, ~50 MB each, ~450 MB. Annualised across v1.x releases (assume one per quarter): about 2 GB. Fits in a GitHub release attachment or an S3 bucket.

The traces are tagged in the release notes with their hashes, and the release-notes generation tool reads them to produce the summary table. The summary table looks like:

| Metric | v1.0 | v1.1 | Delta |
|---|---|---|---|
| Cold-start to first-paint (ms) | 287 | 264 | -8.0% |
| Idle CPU (%) | 0.42 | 0.38 | -9.5% |
| Scroll p99 frame time (ms) | 14.2 | 13.8 | -2.8% |
| FFI p99 (µs) | 380 | 410 | +7.9% |

That table goes in the release notes. It's the credible answer to "is carbon-native getting faster" — yes-or-no, with numbers.

The archive also unblocks the public benchmarks page (deferred to v1.1+; see `01-v1.md§v1.4`). The page is a static site that reads the latest archive and renders the numbers. No additional infrastructure needed; it's a `pnpm build`-produced HTML file deployed to GitHub Pages.

## What to do when a release regresses

The archive makes regressions visible. The question is how we handle them.

Two cases. **Case 1: the regression is intentional.** A v1.1 change improves correctness at the cost of perf (e.g., adding text shaping for CJK, which is a few-MB binary cost). The release notes say so explicitly: "Cold-start regressed by 18 ms because of CJK shaping. The new floor is X ms; we will reclaim some of this in v1.2 via [follow-up plan]." This is honest and the right call.

**Case 2: the regression is unintentional.** Someone landed a PR that nudged the metric across the threshold incrementally over the cycle, with each nudge passing CI variance. This is the failure mode CI guards alone don't catch — the death of a thousand cuts. The archive catches it because the cumulative drift across the release cycle is visible even when each individual PR's drift is below threshold. The remediation is investigation: bisect across the v1.0 → v1.1 commit range, find the nudges, fix or accept them.

For both cases, the archive is the data substrate. Without it we can't tell that a regression happened, much less localise it.

## Tools, in order of importance

The Tracy tooling stack:

- **`tracy-client` crate**: the Rust-side instrumentation library. Adds zones, frame marks, plot points. Already cited in `02-binary-size-and-cold-start/tracy-instrumentation.md`.
- **Tracy GUI**: the official capture/visualisation tool. Used for interactive investigations; not used in CI.
- **`tracy-capture` (headless)**: the standalone capture client. Run on CI runners; produces `.tracy` files.
- **`tracy-import` (custom)**: a small Rust crate we maintain that parses `.tracy` files and exposes per-zone aggregates programmatically. Used by the CI diffing helper. Not yet written; ~200 lines once we get to it.
- **`tracy-csvexport`**: official tool that exports trace data to CSV. Useful for quick analysis in pandas/jupyter when investigating a specific question.

Adjacent tools we use for things Tracy doesn't cover:

- **`criterion.rs`** for FFI microbenchmarks. The kernel-side FFI cost is too small to capture in Tracy zones (zone overhead is comparable to the call itself); criterion runs the call millions of times and gives statistical results.
- **`dhat`** for allocation tracking. Tracy can do this with `tracy-client/sampling` but it's heavyweight; dhat is more focused.
- **`perf`** (Linux), **Instruments** (macOS), **Windows Performance Recorder** (Windows) for OS-level investigation. When Tracy says "this zone is slow" and we don't know why at the CPU level (cache miss? branch miss? syscall?), the OS-level tools are the next step. None of them is in CI; they're investigation-time tools.

## Common pitfalls

A few traps we should not fall into.

**Don't add zones inside hot inner loops.** Zone overhead is small but not zero. A 30-ns zone inside a per-pixel loop is a 30-ns slowdown per pixel; for a 10-megapixel surface that's 300 ms of overhead. Zones go at *phase* boundaries (per-frame, per-subsystem, per-major-step), not at iteration boundaries. The instrumentation file calls this out; worth re-emphasising.

**Don't ship Tracy in release builds.** The feature flag is the gate. Release CI builds without `--features tracy`. If a release binary ever has the Tracy crate linked, that's a build-config bug; cross-check via `cargo tree` in the release pipeline.

**Don't compare traces across hardware.** Cold-start on a laptop vs a desktop vs a CI runner gives wildly different numbers. The per-release archive runs on a fixed canonical runner; the per-PR comparison runs on whichever runner was assigned. Cross-runner comparisons are noise.

**Don't trust a single capture.** Variance is real. Median of three is the minimum honest practice. For a precise number — "cold-start is 264 ms" — run more iterations until the standard error is below 5%.

**Don't rename zones casually.** The diffing infrastructure assumes zone names are stable across releases. Renaming a zone breaks the diff for that PR. If a rename is necessary, plan it as a "perf debt" change and document it; the next release's diff will have a one-time gap.

## Effort and timeline

The Tracy zones themselves land in `02-binary-size-and-cold-start/tracy-instrumentation.md`'s timeline (a person-week, give or take). This epic's contribution on top is:

- The CI diffing helper: 2–3 days. A small Rust binary that consumes two `.tracy` files and produces a JSON diff. Runs in CI; comments on PRs.
- The release archive workflow: 2–3 days. A GitHub Actions job that captures the canonical scenarios on release tag, uploads traces to S3 (or release attachments), and updates the numbers table in the release notes.
- The public benchmarks page: 1–2 weeks. A static site (Astro, probably) that reads the archive and renders historical perf numbers. Deferred to v1.1.

Total Tracy-related work to v1.0 GA: about a person-week beyond the foundational instrumentation. The leverage is enormous; this is among the highest-value engineering investments in the entire roadmap.

## Open sub-questions

1. **Where do trace archives live long-term?** GitHub release attachments work but are tied to release tags (deleting a tag would lose them). S3 / R2 / GCS bucket is more durable but adds an ops dependency. Probably ship with GitHub attachments for v1.0, migrate to S3 in v1.1+ if the volume grows.

2. **Do we publish raw traces or only summaries?** Raw traces let third parties verify our claims; they also expose internal phase names that may be implementation detail we'd rather not commit to. Probably ship summaries publicly, raw traces on request. Revisit if a competitor or evaluator asks for raw data.

3. **Tracy on macOS arm64 — fully working?** The Tracy project's CI covers it; community reports are positive. Worth verifying on day one of the instrumentation work that captures and diffs work end-to-end on M1/M2 hardware. If there's a platform gap, it shows up early.

4. **What's the policy on zones that get added per-PR for one investigation?** A zone added to investigate a specific regression often gets left in "in case it's useful again." Cumulatively that bloats the trace. Convention should be "zones live in `lib.rs`-style canonical locations, not scattered throughout; PR-investigation zones get reverted with the PR or promoted via review." Worth a `tracy-zones.md`-internal style doc once the codebase grows.

5. **JS-side instrumentation story?** Tracy doesn't help here. We need either bytecode-level counters in QuickJS (mod the engine) or a frame-profiler in the devtools that reads the JS execution events. Both are larger projects; deferred until devtools epic gets to a frame-profiler view.

These are practical questions; they don't block any near-term work. They settle as the workflow matures.
