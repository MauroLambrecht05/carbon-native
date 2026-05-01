# Cross-thread signals

Plugins run on their own threads. The kernel's UI thread is a single OS thread that owns the JS runtime, the scene graph, the layout engine, and the paint loop. Plugins write data — CPU usage from sysinfo, log lines from a tail follower, audio levels from a coreaudio bridge, mouse position from a global hook — into channels that the framework needs to surface as Solid signals on the UI thread. The naive implementation is wrong in several entertaining ways. This file describes the right shape.

The headline: **MPSC queue + atomic-or-cell per signal, drained at frame start, with a coalesce policy chosen at the bridge layer.** 60 plugin updates per second collapse to one apply per frame. 1000 plugin updates per second still collapse to one apply per frame, with the high-rate value made available either as "latest" or "all" or "throttle" depending on what the consumer asked for.

## What's wrong with the naive version

The wrong shape is "plugin thread directly writes the signal value." Solid's signal write is not thread-safe — the dependency-graph mutation, the observer notification, the effect-scheduling logic all assume single-threaded access. A plugin writing from another thread corrupts the graph immediately. The first symptom is intermittent crashes that look like "node has wrong observer count"; the second symptom is the garbage collector chasing dangling references; the third symptom is a multi-day debugging session.

Slightly less wrong but still bad: the plugin thread acquires a mutex on the signal, writes the value, releases. This avoids corruption but introduces lock contention between the plugin thread (writing constantly) and the UI thread (reading occasionally). Worse, the UI thread now sometimes blocks on a plugin thread that's iterating its sample buffer, which is exactly the latency profile a UI doesn't want. And the effect-scheduling logic still isn't thread-safe — the mutex protects the cell value but not the observer set, the lane queue, or any of the other reactive infrastructure.

The right shape splits the value-write from the effect-trigger. The plugin thread writes the *value* into a thread-safe cell (atomic for primitives, mutex-protected slot for compound types). The plugin thread *separately* sends a notification ("this signal has new data") through an MPSC queue to the UI thread. The UI thread, at frame start, drains the queue, dedupes by signal ID (so 60 notifications for the same signal collapse to one), and walks the affected observer set with the latest value pulled from the cell. All reactive-graph mutation happens on the UI thread, single-threaded; the cross-thread part is just the value-cell and the notification queue.

## The architecture

```
plugin thread                          UI thread
─────────────                          ─────────────
plugin emits value ─→ host channel
                          │
                          ▼
            ┌─────────────────────────┐
            │ atomic value cell       │     (per signal id; primitives use
            │ (or Mutex<Value>)       │      AtomicU64/etc, compound use
            └─────────────────────────┘      Arc<Mutex<...>> with try_lock)
                          │
                          ▼
            ┌─────────────────────────┐
            │ MPSC notification queue │     (lock-free; many producers, one
            │ (just signal IDs)       │      consumer; bounded with overflow)
            └─────────────────────────┘
                          │
                          ▼ (UI thread drains at frame start)
            ┌─────────────────────────┐
            │ coalesce slot           │     (HashMap<SignalId, ()>; dedups
            │ (drain → apply)         │      multiple notifications per signal)
            └─────────────────────────┘
                          │
                          ▼
            for each id in slot:
              read latest value from cell
              call signal.set(value)         (now on UI thread, single-threaded)
                          │
                          ▼
            scheduler enqueues affected effects in their lanes
                          │
                          ▼
            frame proceeds (input lane, normal lane, etc.)
```

The hot path on the plugin side is two operations: a value write to the cell, and a queue push. Both are O(1) amortised. For a 1 kHz audio signal, the plugin spends roughly 200 nanoseconds per update on this path — well under the time budget per sample. For a 60 Hz sysinfo signal, the cost is invisible.

The UI thread's per-frame cost: drain the queue (a few queue pops per signal), iterate the deduped slot (a hash-map walk over typically 1-10 entries), pull latest values from cells (one atomic load each), call `signal.set` for each (Solid's normal write path, single-threaded). Total: under 5 microseconds for a typical frame with a handful of cross-thread signals active. Negligible.

## Coalesce policies

The coalesce policy is set at signal creation:

```ts
const cpu = nativeSignal<number>("sysinfo::cpu_usage", 0, { coalesce: "latest" });
const logs = nativeSignal<string[]>("logger::lines", [], { coalesce: "all" });
const debug = nativeSignal<DebugFrame>("plugin::frame", emptyFrame, {
  coalesce: { kind: "throttle", everyFrames: 4 },
});
```

The three policies:

**`"latest"` (default).** One apply per frame, latest payload wins. The notification queue may receive 60 notifications for this signal in a frame; the dedup slot reduces them to one entry; at drain time we pull the latest value from the cell and apply it once. This is the right policy for analog signals where intermediate values don't matter — CPU percentage, mouse position, audio level. The user only ever sees the most recent value, dropping intermediates is correct.

**`"all"`.** Every value applied as it arrives, no coalescing. The plugin can emit a sequence of values (log lines, terminal output, key events) where each one matters as a separate event. Implementation: bypass the dedup slot entirely; process notifications in arrival order; call `signal.set` per value. The signal's own equality check still suppresses duplicate-value runs (so two identical log lines in a row don't trigger two effect runs unless the consumer wants that — which is what `equals: false` is for).

The catch with `"all"`: per-frame work scales with notification count. A plugin emitting 1000 events per second under "all" produces 1000 effect runs per second, which would absolutely blow the frame budget. The mitigation is convention: `"all"` is for sequences where each value is meaningful and the rate is bounded (log lines at human typing speed, key events, gesture events). For high-rate streams that want the full sequence, the right answer is to batch on the plugin side — emit "here are the last N samples" once per frame instead of N times per frame. The framework can't enforce this; documentation has to.

**`{ kind: "throttle", everyFrames: N }`.** Latest-wins but only applied every N frames. Useful for debug overlays, telemetry, low-priority widgets. Implementation: same as "latest" but with a frame counter; skip the apply unless `(frameCount % everyFrames) == 0`. The cell still updates every frame on the plugin side (the underlying writes are unconditional); we just don't propagate them to Solid every frame.

There's an obvious fourth policy — `"first"`, take only the first value and ignore subsequent — that we deliberately don't ship. The use case is "I just want to know it happened once" but that's better expressed as a one-shot effect that unsubscribes after the first value, not as a coalesce policy.

## The bridge layer

The bridge is the code that lives between the plugin host and Solid's signal. It owns the cell, the notification subscription, and the coalesce dispatch. Sketched:

```ts
function nativeSignal<T>(
  channel: string,
  initial: T,
  opts: { coalesce?: CoalescePolicy } = {}
): Accessor<T> {
  const policy = opts.coalesce ?? "latest";
  const [get, set] = createSignal<T>(initial, { equals: false });

  const sub = getHost().listen(channel, (value: T) => {
    // This callback runs on the UI thread (queue is drained UI-side),
    // so signal.set is safe.
    if (policy === "all") {
      set(() => value);
      return;
    }
    if (policy === "latest") {
      // Latest is implemented as "always apply the most recent at drain".
      // The host's channel infrastructure may already coalesce — if so,
      // we get one callback per frame with the latest. If not (the host
      // calls us per emit), we coalesce here via the scheduler's slot.
      scheduler.enqueueCoalesced(`native:${channel}`, () => set(() => value));
      return;
    }
    if (policy.kind === "throttle") {
      const n = policy.everyFrames;
      scheduler.enqueueThrottled(`native:${channel}`, n, () => set(() => value));
      return;
    }
  });

  onCleanup(() => sub.unsubscribe());

  return get;
}
```

A few things this elides for clarity:

- **Where coalescing actually happens.** Below the bridge, the host's channel infrastructure may itself coalesce per signal (this is the right place for the per-signal MPSC queue + atomic cell described above — at the plugin-loader layer, not in JS). If it does, the JS-side bridge sees one callback per frame and the policy logic is mostly redundant. If the host doesn't coalesce, the JS-side scheduler slot does it. We design for both — the host-side coalescing is an optimization that bypasses the slot when present.
- **Suspense on first value.** A native signal with a sentinel "no value yet" state can throw a `SuspensePromise` on read until the first value arrives. The Char spec sketches this; we can layer it on as an opt-in. See `reactive-primitives.md` for how it interacts with Suspense.
- **Error routing.** If the channel emits an error payload (the plugin crashed, the channel disconnected), the bridge calls `propagateErrorToBoundary(err)` instead of `set(value)`. Same shape as render-time errors; the same `<ErrorBoundary>` catches it.

## Drain ordering

Cross-thread signal coalesced applies happen *before* any lane drains. The reasoning is in `lane-aware-scheduler.md`: native-signal applies are the source of new data each frame, and downstream effects in the input/normal lanes need to see them. If we drained coalesce *after* normal lanes, plugin-driven cascades would be deferred to the next frame, adding a frame of latency.

This ordering does mean that an effect in the normal lane that writes a signal that's *also* a native-signal cell (rare, but possible — a plugin and the user code both write to the same logical state) sees the user-write applied during normal lane and the plugin-write applied at the start of next frame. The two are not conflicting because they go through separate paths; the cell's last write wins regardless. But it's worth flagging in documentation.

## What runs on which thread

**Plugin thread:**
- The plugin's own logic.
- Writes to the value cell (atomic for primitives, `try_lock`-then-write for compound types — never block waiting for a mutex).
- Pushes onto the MPSC notification queue.
- Crucially, *does not* call into Solid, the JS runtime, or the framework directly. The seam is the cell + queue.

**UI thread:**
- Frame loop, vsync subscription.
- Drains the MPSC queue at frame start.
- Iterates the deduped slot.
- Pulls latest values from cells.
- Calls `signal.set` (Solid, single-threaded).
- Runs all effect drains.
- Calls `host.requestLayout` / `host.requestPaint`.

**Worker threads (out of scope for v1).**
- Plugins that want long-running CPU work spawn worker threads themselves; those threads talk back to the plugin thread (or directly to the cell+queue if the host exposes that path). Workers don't appear in the framework layer's surface; they're a plugin-internal concern.

## The MPSC queue choice

For Rust, `crossbeam::channel::unbounded` (MPSC) is the standard choice. Lock-free, well-maintained, fast under contention. The downside is unbounded growth — a plugin emitting 1 GHz of notifications faster than the UI thread can drain them piles up memory.

Mitigation: the queue is bounded (e.g. 4096 entries). Producer-side overflow drops the oldest notification. The cell still has the latest value, so dropping notifications doesn't lose data — the consumer reads the cell on next drain, gets the most recent value, and the dropped notifications were redundant anyway (they would have all converged on the same cell read). For `"all"` coalesce policy, dropping notifications *does* lose data, but at that emit rate the system is broken regardless and "your sequence got truncated under load" is an acceptable failure mode.

For `"all"` specifically, the right answer might be a separate per-signal queue with the actual value payloads, sized by the signal's `bufferSize` option (default 64?). That's a v1.1 refinement — v1 ships with the simple notify-only queue and `"all"` is documented as "best-effort, don't push faster than the UI can drain."

## The atomic cell choice

For primitive types (numbers, booleans, small strings), we use `AtomicU64` with NaN-boxing or a similar tagged-pointer scheme — the cell holds 64 bits and the writer + reader both use atomic operations. Cost: nanoseconds.

For compound types (arrays, objects, structs), we use `Arc<Mutex<T>>`. The plugin thread acquires the mutex, writes the value, releases. The UI thread acquires it on drain, reads the value, releases. Mutex contention is bounded because the UI thread only reads once per frame; the plugin thread only writes when it has new data. In practice the mutex is uncontended unless the plugin writes mid-frame — which is fine, the plugin's write briefly delays the UI's read but only by microseconds.

For very-high-rate compound types (audio buffers, big debug frames), the right answer is a triple buffer or a ring buffer with overwrite-on-full. The Char spec mentions this for "the very-high-rate case (audio streams, gesture recognizers)." We don't ship that in v1; sysinfo-shaped use cases are well-served by the mutex path. v1.1 can add a `bufferKind: "ring"` option to `nativeSignal` if a real workload demands it.

## Cancellation and lifecycle

A `nativeSignal` is created inside a Solid scope (component scope, app scope, or any scope). When the scope disposes:

- `host.listen(channel, ...)` is unsubscribed — the host stops delivering events.
- The atomic cell + MPSC queue references are dropped (Rust handles this via `Arc`).
- The Solid signal is disposed via Solid's normal cleanup path.

A `nativeSignal` created at app scope (e.g. in `App()`'s body) lives for the whole app and never unsubscribes during normal operation. A `nativeSignal` created in a child component unsubscribes when that component unmounts. This matches the lifecycle of any other Solid primitive created in a scope — the framework's standard cleanup ordering handles it.

## Suspense interaction

A useful pattern: a native signal that hasn't received its first value can throw a SuspensePromise on read, so a `<Suspense>` boundary shows a fallback while the bridge waits for the plugin's first emit. The Char spec sketches this:

```ts
function suspendingNativeSignal<T>(channel: string): () => T {
  let value: T | undefined;
  const sig = nativeSignal<T | undefined>(channel, undefined);
  // ... effect that captures resolved value, throws if undefined
}
```

The pattern is opt-in. Vanilla `nativeSignal` returns the initial value while waiting for the plugin; the suspending variant throws SuspensePromise.

For v1, ship vanilla `nativeSignal`; document the suspending pattern as a recipe. It's small enough that user code can write it inline; the framework doesn't need to bake it in.

## Example: 60 Hz sysinfo plugin

```tsx
import { nativeSignal } from "@carbon/runtime";
import { createMemo } from "solid-js";

function CpuMeter() {
  const cpu = nativeSignal<number>("sysinfo::cpu_usage", 0, { coalesce: "latest" });
  const formatted = createMemo(() => `${(cpu() * 100).toFixed(1)}%`);
  return <Text>{formatted}</Text>;
}
```

The sysinfo plugin samples CPU every 16 ms (60 Hz). Each sample writes to the cell and pushes to the queue. The UI thread, on its frame tick, drains the queue, finds one entry for `sysinfo::cpu_usage`, pulls the latest value from the cell, and calls `signal.set`. The `cpu` signal updates; the `formatted` memo recomputes; the text node's setter fires once with the new percentage. Total per-frame UI work: a queue pop, a hash-map lookup, an atomic load, a signal write, a memo recompute, a setter call. Microseconds.

Now consider the same plugin running at 1 kHz (one sample per millisecond). Plugin thread does 16 writes per frame to the cell + 16 queue pushes. UI thread drains 16 notifications, dedupes them to 1 entry (because they're all for the same signal id), pulls one value from the cell, runs the same single signal-update path. The user sees the same FPS-aligned behavior as the 60 Hz case. The "1 kHz" only affects how recent the displayed value is, not how much UI work happens.

## Example: terminal cell stream with `"all"`

```tsx
function Terminal() {
  const lines = nativeSignal<string[]>("terminal::lines", [], { coalesce: "all" });
  return (
    <For each={lines()}>
      {(line) => <Text>{line}</Text>}
    </For>
  );
}
```

Each emitted line goes through the bridge with `"all"` coalescing. The signal value is the *whole array*, which the plugin appends to and re-emits. If the plugin emits 60 lines per frame, the signal updates 60 times that frame; `<For>` reconciles 60 times. This is the case where `"all"` can become expensive — `<For>` reconciliation per emit is real work.

The right plugin-side pattern is to coalesce *on the plugin side*: collect lines for one frame, emit the full new array once per frame. The framework can't force this; convention has to. A future API shape might be `nativeSignal<T>(channel, initial, { coalesce: "buffered", maxRate: 60 })` that buffers values and emits them in groups, but v1 doesn't ship that.

## What this enables

- Plugins are first-class data sources for the UI without compromising the UI thread's frame budget.
- High-rate plugin data (audio, system monitors, mouse position, gesture recognizers) doesn't flood the JS heap.
- Suspense-style "wait for first value" patterns are achievable via the suspending variant.
- The DSL's `native signal cpu = sysinfo::cpu_usage` lowers cleanly into `nativeSignal("sysinfo::cpu_usage", 0)` — the call shape is exactly what the DSL emits today.

## Effort estimate

- **MPSC queue + atomic cell on the host side.** Rust work in `runtimes/mini`. About 1 week.
- **Bridge layer in TypeScript.** The `nativeSignal` factory, coalesce policy logic, scheduler-slot integration. About 1 week.
- **Suspense interaction (optional).** About 0.5 weeks.
- **Tests, including high-rate stress tests.** About 1 week.

Total: 3-3.5 person-weeks. Lower risk than `lane-aware-scheduler.md` because the seams are cleaner — we own both sides (host and bridge) and there's no Solid-internal interposition.

## Comparison to other systems

**React Native's bridge.** Async, JSON-serialized, batched. Plugins call into the JS thread via the bridge's message queue. Each message is a JSON payload. The cost is real and known — the new architecture (JSI) replaces the JSON bridge with synchronous host objects. Our model is more like JSI than the old bridge: synchronous reads of an in-memory cell, no JSON.

**Lynx's dual-thread model.** Two JS contexts in-process, sharing element handles. Cross-thread is via shared atomic state. Our model is single-thread on the JS side; cross-thread is only between native plugin threads and the JS thread. Less complexity, fewer guarantees, but matches our architecture.

**Solid's `from`/observable adapters.** Solid has primitives for adapting external observables into signals. They don't do coalescing; they don't know about frame phasing. Useful as inspiration; not directly applicable.

**Flutter's `Stream` to `ValueListenable` adapters.** Similar shape — bridge an async source into a synchronously-readable cell. Flutter coalesces at the adapter; we coalesce at the bridge.

The pattern: every framework that has cross-thread data sources eventually builds an explicit coalesce + frame-aligned drain. We're not doing anything novel; we're picking a reasonable shape from prior art.

## Open sub-questions

1. **Does the host coalesce at the C-ABI level, or is coalescing purely a JS-side concern?** Today the proposal is "the host can coalesce as an optimization, JS-side coalescing is the fallback." If the host always coalesces, the JS-side slot is dead code most of the time. If the host never coalesces, the JS-side slot is on every event. Probably the right answer is "the host coalesces for high-rate channels (declared in plugin manifest)" but that's a plugin-system concern (see `03-plugin-system/`).

2. **Ring-buffer-based `bufferKind` for very-high-rate streams.** Audio streams, gesture recognizers, debug frame captures — these benefit from a ring buffer that the plugin writes into and the UI samples. v1 doesn't ship this; v1.1 might.

3. **What happens on plugin crash?** The host has a "channel failed" event. The bridge maps it to `propagateErrorToBoundary`. But what should the cell value be after the plugin crashed and before it restarts? Today: stays at the last value. Alternative: clear to initial. Probably "stays at last" is right (otherwise UI flickers on every plugin restart) but worth confirming.

4. **Backpressure to plugins.** If the UI thread is consistently behind, can it tell plugins to slow down? Today: no. Plugins emit at their own pace; the queue overflows; we drop notifications. A future API might let plugins query "how far behind is the UI?" but it's not v1.

5. **Naming.** `nativeSignal` is the Char-spec name. It's fine. Alternative: `pluginSignal`. The DSL's `native signal x = a::b` syntax suggests `native` is the right word, and it lines up with `native fn`. Stick with `nativeSignal`.

These are details that resolve as the bridge takes shape; none block the v1 design.
