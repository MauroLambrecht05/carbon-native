# Tracing and profiling

This file is the developer-facing side of the tracing and profiling story. The kernel-side instrumentation foundation lives in `02-binary-size-and-cold-start/tracy-instrumentation.md`; this file describes how that foundation is exposed to plugin authors and app authors, what `tracing`-crate-style logs look like in carbon-native, and how the `--debug` flag relates to per-frame profiling.

The split: that file is "what the kernel records about itself." This file is "what app authors and plugin authors record about their own code, and how it ends up where they can read it."

## What we ship to app authors

Inside any carbon-native app's JS code, an author can write:

```ts
import { trace } from "@carbon/trace";

trace.span("expensive-update", () => {
  // ... do work ...
  trace.event("milestone", { detail: 42 });
});
```

The `span` call records a duration zone; the `event` call records a point-in-time event with structured data. Both go through a low-overhead JS-to-Rust bridge into the kernel's tracing layer, which fans out to:

- **Tracy zones** — when the kernel was built with `--features tracy`, app spans show up alongside kernel spans on the same timeline. The developer can see "my JS update took 12 ms" relative to "the kernel's paint took 3 ms."
- **The dev-mode inspector** — app spans show up in the IPC log panel and the frame timeline panel.
- **Structured logs** (the `tracing` crate's structured-log path on the Rust side) — span entries flow to whatever subscriber is configured. In dev that's the terminal; in release it's a rotating log file.

The `@carbon/trace` package is tiny — under 1 KB minified. It's a wrapper around two host-call shapes (`carbon_js_trace_span_begin/end`, `carbon_js_trace_event`) that the kernel exposes when tracing is compiled in. With tracing compiled out, the JS calls become no-ops with zero per-call overhead.

## What we ship to plugin authors

Plugins get the same tracing primitives, in their native language. For Rust plugins:

```rust
use carbon_plugin_sdk::trace;

#[command]
fn read_clipboard() -> Result<String, ClipboardError> {
    let _span = trace::span("clipboard::read");
    let data = platform::read_clipboard()?;
    trace::event("read_succeeded", &[("size", data.len())]);
    Ok(data)
}
```

For C/C++/Zig plugins, equivalent C macros are exposed via `carbon_sdk.h`. Internally these resolve to the same kernel-side trace bridge.

Plugin spans are attributed to the plugin in the inspector panels — the developer sees "carbon-clipboard::read took 4 ms" without having to dig through unattributed traces. This is critical for performance debugging in apps with many plugins; a "slow frame" needs to be traceable to "this specific plugin's command was the culprit."

## The `--debug` flag

`carbon dev --debug` and `carbon run --debug` enable verbose runtime tracing — every reactive update, every plugin invocation, every paint, every layout pass produces a structured-log entry. The expected user is "I'm investigating a specific issue and need to see exactly what's happening."

The output goes to the terminal where carbon was started, formatted with `tracing-subscriber`'s nice human-readable layout (timestamps, level, span context, fields). With `--json`, output is JSON Lines for tooling.

In release builds, `--debug` is still functional but produces less detail (some spans are gated behind `#[cfg(debug_assertions)]` or behind feature flags). The principle: shipping carbon-native apps to users should not pay any tracing overhead unless the user explicitly enables it.

## How tracing relates to the inspector

The inspector (`inspector-panels.md`) is a real-time view; the tracing system is a record-and-replay view. They share data sources:

- **Inspector**: streams live events to a connected client. Optimised for "show me what's happening right now in the running app."
- **Tracing**: writes events to log files / Tracy captures / structured logs. Optimised for "let me look at what happened during this 30-second session, in detail, after the fact."

A developer typically uses the inspector during initial exploration ("what's this state look like?") and tracing for performance investigation ("why does scrolling feel jittery?"). Both data flows are unified at the source — the same `trace::span` call feeds both, with the inspector subscribing as a real-time observer and the tracing subsystem capturing for archival.

## Per-frame timeline integration

In dev mode, the inspector's frame timeline panel uses the trace data to render a flame-graph-style view of each frame: input dispatch, JS effects, layout, paint, present, with each phase's spans nested under it.

App spans and plugin spans appear in this timeline at their respective frame positions. A developer who suspects "this frame was slow because of my custom plugin" can see exactly where in the frame the plugin's work landed.

The frame timeline is meaningful only when the kernel is built with `--features tracy` or with the inspector enabled. Release builds without these features produce nothing for the timeline; that's correct — production apps shouldn't pay the tracing overhead.

## Sampling profilers and `perf`

For investigating issues that the in-process tracing can't surface (page faults, kernel-time issues, cache-miss patterns, lock contention), out-of-process profilers are the right tool. `perf` on Linux, Instruments on macOS, Windows Performance Recorder on Windows.

We don't ship a tool for these; we document the conventions for using them with carbon-native:

- **Symbol availability**: per `09-distribution-and-updater/reproducible-builds.md`, debug symbols (dSYM, PDB, debuginfo) are uploaded to a symbol server keyed by build ID. Profiler tools fetch matching symbols and produce readable stacks.
- **Tracy + perf coexistence**: a profiling session can run both — Tracy for in-process zone-level detail, `perf` for system-level sampling. Tracy data is application-level; `perf` data is kernel/system-level. They complement each other.
- **Tracy snapshot artifacts**: archived per release in CI (`16-performance-baselines/ci-guards.md`). A developer investigating a regression can compare the current Tracy capture against the captured baseline from the previous release.

## What `tracing-subscriber` defaults to

In `dev` mode: human-readable layered subscriber, level INFO by default (DEBUG with `--debug`, TRACE with `--debug --verbose`). Goes to stderr. With `--json`, JSON Lines.

In release mode: rotating-file subscriber via `tracing-appender::rolling::daily`, written to the OS-conventional state dir (`%APPDATA%/MyApp/logs/`, `~/Library/Logs/MyApp/`, `~/.local/state/MyApp/logs/`). Default level WARN. App authors can override per release via the kernel's logging config in `carbon.toml`.

## What happens to trace data in release builds without an explicit `--debug`

Nothing. The default release log level is WARN. Spans run as no-ops if no subscriber is consuming them at TRACE/DEBUG level. The runtime overhead is the cost of the host-call dispatch (10–20 ns per span entry/exit), which is small enough to not matter.

If an app author wants their production app to ship with INFO-level structured logs (for support purposes), they can set `[logging] level = "info"` in `carbon.toml`. The default is conservative.

## Telemetry — explicitly NOT tracing

Tracing data stays on the user's machine. There is no automatic upload of any tracing or log data to any server. Per the security guardrails (see `04-security-and-capabilities/threat-model.md`), carbon-native does not collect telemetry, and the tracing system is not a back-channel for data exfiltration.

If an app author wants to upload crash reports or error traces (e.g., to Sentry), that's an explicit `carbon-sentry` plugin or equivalent — fully app-authored, fully consented to by the end user. Not a framework default.

## What this enables

Once the tracing layer is solid, app authors can write performance-sensitive code without the "I think this is slow but I can't prove it" paralysis. They can profile their app, find hot spots, fix them, and verify the fix on the same data.

Plugin authors can attribute slowness to specific commands or branches, ship their plugins with confidence about performance characteristics, and respond to bug reports with concrete trace data rather than guesses.

The framework team can collect crash and performance data (when explicitly contributed by users) without instrumenting apps or compromising privacy.

## Open sub-questions

1. **`@carbon/trace` package — first-party npm package or something else?** First-party makes sense; the package is small. But "first-party npm package" is its own ecosystem decision (does the framework team publish to npm? Under what scope?).
2. **Trace sampling at scale.** When a long dev session produces millions of trace events, is there a sampling story? Probably not in v1; defer until a real user hits the limit.
3. **Per-plugin trace level controls.** A plugin author might want their plugin's trace level controllable independently. Standard `tracing` crate supports this via target-based filters. Worth exposing in the plugin SDK explicitly.
4. **Async-trace integration.** When a plugin awaits across an async boundary, the span context needs to follow. `tracing` crate handles this; the JS-side `@carbon/trace` would need a helper too. Maybe v1.1.
5. **Trace data and PII.** App authors shouldn't put user data into trace fields by default; the tracing system has no built-in redaction. A `safe()` wrapper that strips known-sensitive fields could be useful but is feature-creep for v1.0.
