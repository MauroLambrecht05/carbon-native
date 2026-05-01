# Tracy instrumentation

Without measurement, every other piece of work in this epic is a guess. We're saying "wgpu is 2.5 MB," "tokio is 0.3 MB," "mimalloc gives 5–15% speedup," "prefaulting saves 2–6 ms" — but until we have actual zones in actual runs of the actual kernel on the actual target hardware, those numbers are estimates from the source material.

This file is the foundation. Every other "perf wins" item depends on this landing first, because without it we can't tell whether the wins are real.

Tracy is the right tool. It's a frame-aligned profiler with about 30 ns overhead per zone. It runs in-process, talks to a Tracy capture client over a TCP socket, and provides flamegraph + per-frame views. Used by Unreal Engine, several AAA game engines, parts of Bevy, and many Rust UI projects.

## What gets instrumented

Two passes, with different goals.

### Pass 1: cold-start phases

A zone for each major phase from `execve` to first paint. The goal: establish a budget breakdown for cold-start.

```rust
let _zone = tracy_client::span!("init: parse args");
// ...

let _zone = tracy_client::span!("init: load carbon.toml");
// ...

let _zone = tracy_client::span!("init: tao window");
// ...

let _zone = tracy_client::span!("init: rquickjs context");
// ...

let _zone = tracy_client::span!("init: load bundle");
// ...

let _zone = tracy_client::span!("init: register plugins");
// ...

let _zone = tracy_client::span!("init: app entry eval");
// ...

let _zone = tracy_client::span!("frame 0: layout");
let _zone = tracy_client::span!("frame 0: paint");
let _zone = tracy_client::span!("frame 0: present");
```

About 20–30 zones cover everything in the cold-start path. Total instrumentation overhead: under 1% of cold-start time.

After Pass 1, we have a cold-start profile that says: "Of 75 ms cold-start, 25 ms is rquickjs context init, 15 ms is bundle load, 10 ms is the first paint, 25 ms is everything else." Now the prioritisation of `extract-wgpu`, `prefault-and-warmup`, etc. is grounded in real numbers.

### Pass 2: per-frame phases

After cold-start, instrument each frame's work:

```rust
let _frame = tracy_client::Client::frame_mark();

let _zone = tracy_client::span!("frame: input dispatch");
let _zone = tracy_client::span!("frame: js effects");
let _zone = tracy_client::span!("frame: layout");
let _zone = tracy_client::span!("frame: paint");
let _zone = tracy_client::span!("frame: damage compose");
let _zone = tracy_client::span!("frame: present");
```

About 6–10 zones per frame. Tracy renders a frame timeline with each zone visualised as a colour band; we can see "this frame, layout took 8 ms, paint took 3 ms, etc."

After Pass 2, we know whether 60 Hz is achievable, where the frame budget goes, and which optimisations would buy us actual headroom.

## What's behind a feature flag

Tracy adds a runtime dependency (the tracy-client crate, ~50 KB) and protocol overhead. Don't ship release binaries with Tracy enabled.

```toml
[features]
tracy = ["dep:tracy-client"]

[dependencies]
tracy-client = { version = "0.17", optional = true }
```

In code, gate every zone:

```rust
#[cfg(feature = "tracy")]
let _zone = tracy_client::span!("phase name");
```

Or use a small macro to keep the zone-creation sites short:

```rust
macro_rules! zone {
    ($name:literal) => {
        #[cfg(feature = "tracy")]
        let _zone = tracy_client::span!($name);
    };
}
```

Build with `cargo build --release --features tracy` to get a Tracy-enabled binary. Without the feature flag, zones are zero-overhead (compiled out entirely).

## How it's used

A typical session:

1. Build the kernel with `--features tracy`.
2. Start the Tracy capture client (a separate GUI program; download from `https://github.com/wolfpld/tracy/releases`).
3. Run the kernel. It connects to the Tracy client over TCP/UDP.
4. Reproduce the scenario you're profiling (cold-start, scrolling a list, opening a settings panel, etc.).
5. Stop the kernel. Tracy shows the captured trace.

Tracy's UI lets you:

- Zoom into a specific frame and see its zone breakdown.
- Compare two captures (before/after a change).
- See call-tree-style stacks within a zone.
- See per-thread timelines.

For CI integration, Tracy can dump captures to disk for offline analysis. We'd add a "trace this scenario, archive the result" step to the perf benchmark suite (`16-performance-baselines/`).

## What we'd specifically look at first

Day-one questions Tracy can answer:

1. **What does cold-start actually break down into?** Source material guesses 75 ms; reality might be 200 ms or 30 ms. Until we measure, we don't know.
2. **What's the per-frame budget on an idle UI?** If the budget breakdown is 5 ms work per frame on idle, damage tracking (`16-performance-baselines/damage-skip-and-idle.md`) is the highest-value win. If it's already 0 ms, damage tracking is moot.
3. **Where does the first-paint time go?** If it's all in layout, layout caching (in `16-performance-baselines/`) is the priority. If it's all in tiny-skia paint, glyph caching is the priority.
4. **What does plugin call latency actually look like in vivo?** Microbenchmarks say 50–150 ns; real app behaviour might be different (cold caches, etc.).
5. **What's the impact of mimalloc** before/after the swap from system default?

## Effort

Pass 1: about 2 days. Pick the phase boundaries, add the zones, verify the resulting Tracy capture is sensible.

Pass 2: about 1 day on top. Per-frame instrumentation is just adding more zones to the already-instrumented event loop.

CI / artifact archival: about 2–3 days more if we want it. Optional for v1.0.

Total: under a week of work. The payoff is everything else in this epic gets honest priorities.

## What's NOT in scope for v1.0 Tracy work

- **Per-allocator instrumentation.** Tracy can profile heap allocations, but turning that on adds overhead and floods the trace with allocation noise. Skip unless investigating a specific allocator question.
- **Tracy-as-a-CI-gate.** "If frame time regresses by 10%, fail the PR." Nice idea, requires automated capture analysis. v1.1 work.
- **Per-plugin zones.** The kernel can instrument the plugin call boundary, but it can't instrument inside the plugin without the plugin opting in. Plugin-side Tracy is a v1.x feature where individual plugin authors add their own zones.
- **Continuous profiling in production.** Tracy is intended for dev/profiling builds. Production profiling needs a different tool (probably `perf`-style sampling). Out of scope.

## Why this is foundational

Most performance-tuning work fails when there's no measurement framework. The team makes a "this should be faster" change, runs the app once, decides "yeah seems faster," and ships it. Sometimes the change was a regression. Sometimes the perceived speedup was randomness in cold-cache I/O. Without a baseline to compare against, you're flying blind.

Tracy gives us:

- A reproducible baseline for any commit.
- Per-zone numbers we can compare across commits.
- Frame-level visibility into where time goes.
- The ability to say "this change saved X ms" with evidence, not vibes.

It's the most leveraged single thing we can land in this epic, because it makes everything else's effort defensible.

## Open sub-questions

1. **Tracy connects over TCP/UDP — is that a problem in security-sensitive dev environments?** Tracy can also write to a file directly. For locked-down environments, file-output is the fallback.
2. **Does Tracy work on macOS aarch64?** Yes. Cross-platform tested on Tracy's own CI.
3. **What about Windows-specific traces (ETW, Windows Performance Recorder)?** Useful for kernel-level investigations (page-fault analysis, GPU work, etc.). Out of scope for v1.0; nice-to-have for deep platform investigations.
4. **In-process Tracy vs perf/dtrace?** Tracy is in-process, requires recompilation, gives the cleanest UI. perf/dtrace are out-of-process, work on any binary, give noisier output. They're complementary; Tracy for the day-to-day, perf/dtrace for "something weird is happening at the kernel level."
