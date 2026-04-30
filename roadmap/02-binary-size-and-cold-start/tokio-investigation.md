# Investigate dropping Tokio from the kernel

This is a live investigation, not a settled decision. The bet: tokio is in the kernel for historical reasons, costs about 0.3 MB of binary size (plus some startup overhead), and probably isn't actually used by anything in the kernel that couldn't be done another way.

If the bet pays off, we drop tokio entirely from the kernel and push it into the `carbon-net` plugin (where it's actually needed for HTTP). The kernel becomes ~300 KB smaller; cold-start gets faster; the dependency tree shrinks. Pure win.

If the bet doesn't pay off (turns out tokio is doing real work in the kernel), we keep it. No harm, no progress on this front.

This file lays out how to investigate, what we'd be looking for, and what each outcome would mean. **It is not a decision yet.** It's a plan to make the decision.

## Why this is even a question

The carbon-mini kernel's UI loop is event-driven via `tao`. It receives input events from the OS, dispatches them to the JSX/Solid layer, runs effects, computes layout, paints, presents. None of this is async-IO-bound. There's no HTTP work. There's no file IO that blocks a dependent UI thread. There's no networking.

Plugins might do async work (HTTP plugins, sqlite plugins, etc.), but plugins ship with their own runtimes. The kernel's plugin loader doesn't *need* tokio — it could fire-and-forget the plugin's async work and trust the plugin to manage its own runtime.

If that picture is correct, tokio in the kernel is solving a problem the kernel doesn't have. About 0.3 MB of binary cost plus per-startup overhead (initialising the executor, the threadpool, the IO driver) for nothing.

But "if that picture is correct" is the question. We don't actually know without instrumenting.

## What's plausibly using tokio in the kernel today

A short audit (without measurement, just from grepping the source):

- The plugin loader: when a plugin is loaded, the plugin's `register` function may spawn tasks that the kernel needs to manage. **Verify whether this is real.**
- HMR: the file watcher (`notify` crate) spawns a background thread that posts events to a channel. Does this need tokio, or is a `std::thread::spawn` enough?
- The JS engine bridge: when JS code does `await fetch(...)`, the fetch goes to a plugin (`carbon-net`). The await needs to suspend the JS execution and resume on completion. Does this require tokio in the kernel, or can the plugin's tokio handle it?
- The `EventLoopProxy::send_event` mechanism: pushing events into the OS event loop from a non-UI thread. Doesn't need tokio.
- Logging / tracing: `tracing` itself doesn't need a runtime; tokio's tracing-subscriber adapter does.

The honest answer: **probably tokio is being pulled in transitively through dependencies, not used directly by the kernel for any IO that matters.** If that's true, the savings are immediate: drop the dependency, watch the binary shrink, watch nothing break.

## How to investigate

Two approaches, ideally done together:

### Approach 1: dependency audit

Run `cargo tree -e features --target=x86_64-pc-windows-msvc` (or your build target) and find every place tokio appears. Mark each as either:

- **A direct kernel use** — a `tokio::*` call somewhere in the kernel source.
- **A direct plugin use** — a `tokio::*` call in a plugin (which the kernel statically links because it's a `path` dep).
- **A transitive use** — a dependency pulls tokio in but the kernel doesn't use it.

Direct kernel uses tell you what would actually break. Plugin uses are about extraction (`extract-audio.md` etc.); after extraction, the plugin compiles separately and the kernel stops seeing those uses. Transitive uses are pure overhead — no kernel code touches them, but tokio still ends up in the binary because some dependency (probably image or rquickjs) links it in.

### Approach 2: try to remove it and see what breaks

The brute-force approach. Remove `tokio` from the kernel's `Cargo.toml`. Run `cargo build`. See compile errors.

For each compile error, decide:
- **Replace with std primitives** (`std::thread::spawn`, `std::sync::mpsc`, etc.) if the use case is "I needed a background thread for this one thing."
- **Push to a plugin** if the use case is "I'm doing IO that the kernel shouldn't be doing."
- **Acknowledge the dependency** if the use case is fundamental to the runtime.

This approach gives you a concrete list of "places tokio is needed" rather than "places tokio is imported."

## What "tokio in the kernel" actually buys us if it's needed

If the audit reveals real uses:

- **Multi-threaded executor**: useful when there's actual CPU-bound work that's worth running on multiple threads. The kernel doesn't have any (paint runs on the UI thread, layout runs on the UI thread, JS runs on the UI thread). Plugin work does, but plugins manage their own.
- **IO-driver**: required for async file/socket IO. The kernel doesn't do any of this. Plugins do.
- **Timers**: tokio's `sleep` is async. But `std::thread::sleep` is sync; for kernel-level timer needs (vsync, frame scheduling, debounce), `tao`'s event loop has its own timer mechanism. We probably don't need tokio's.

Of these, the only one that might actually be load-bearing is the IO-driver, and that's a plugin concern.

## What replaces tokio if we drop it

Likely candidates per use case:

- **Background threads**: `std::thread::spawn`. Cheap. Always works.
- **Channels**: `std::sync::mpsc::channel` for cross-thread messaging. Already in the standard library.
- **Async-shaped work** (where async syntax is convenient): `pollster::block_on` for blocking on a future, `futures-channel` for async-style channels. Both small, no executor required.
- **The file watcher**: `notify` crate spawns its own thread; doesn't need tokio.
- **Plugin async**: each plugin brings its own tokio (or alternative). Cross-plugin async is bridged through the kernel's event-pump (see `03-plugin-system/abi-design.md`).

The "smol" or "embassy" lighter-weight async runtimes are alternatives if we genuinely want async-syntax in the kernel without tokio's footprint, but they're trades — adding 100–200 KB instead of tokio's 300 KB. Probably not worth it.

## The investigation outcome we're targeting

Step 1: do the audit. (1 day of work.)

Step 2 (if audit shows tokio is mostly transitive or plugin-side):
- Remove tokio from kernel Cargo.toml.
- Replace any direct-kernel uses with std primitives.
- Verify all kernel tests still pass.
- Verify the binary actually shrank (`cargo bloat --release --crates` before/after).
- Verify plugins still work (they have their own tokio).

Expected savings: 250–350 KB of binary.

Step 3 (if audit shows tokio has real kernel-side uses):
- Document each one.
- Decide whether each could be replaced.
- If replacement is too expensive, accept tokio stays in the kernel.

The investigation might produce a partial result — "we dropped most of tokio's usage but kept it because of one specific need." That's still a win if the binary shrinks.

## When does this investigation happen?

After Tracy zones (`tracy-instrumentation.md`) are wired in, so we can measure the difference. After the wgpu/audio/image extractions (those are bigger wins; do them first). Probably mid-v0.5 cycle.

If the audit is quick (a day) and produces an unambiguous "drop it, nothing depends on it" result, the actual removal is half a day. If it produces an ambiguous result, the removal is multi-day.

## Open sub-questions

1. **Does `rquickjs` need tokio?** Possibly. It might use it for promise scheduling or something. If yes, that's a real reason to keep tokio. The audit will tell.
2. **Does `tao` need tokio?** Probably not — tao's event loop is its own thing. Verify.
3. **Does file watching genuinely need a runtime, or is `notify` self-contained?** `notify`'s own threads handle the watch; the kernel just needs to receive events. Probably fine without tokio.
4. **What does the cross-plugin async bridge look like?** The kernel needs to deliver async results from plugin A to plugin B (or to JS code that's awaiting). Today that probably uses tokio's executor. Without tokio, what's the bridge? Likely: a message-passing primitive over channels, with the JS engine's microtask queue handling the resume side. Implementation detail to design when removing tokio.

These are dependent on the audit outcome. Don't pre-design before measuring.
