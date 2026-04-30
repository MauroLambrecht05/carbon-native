# 07 — Reactivity and Scheduling

## What "reactivity" buys and what it costs

Reactivity is a contract: **components describe what they would draw
given some state; the framework re-runs them when the state changes**.
The performance question is the size of "re-runs them": all of them
(React with virtual DOM diffing), only the affected components (React
with `memo`/keys), or only the affected subscribers per primitive
(Solid, MobX, Vue 3 refs).

Solid pioneered the third. The cost-vs-benefit:

- **Wins:** updates touch only the directly-subscribed effects. A
  signal mutation costs O(1) per subscriber, not O(tree). Re-renders
  that don't matter never run.
- **Costs:** allocations per signal/effect/computation; dependency-
  tracking overhead on every read; closures must be created per
  derived value; cycles can form if not careful.

For an engine like Carbon's, the win is huge — the renderer is
already dirty-region aware, and the natural granularity of update
(a `text(...)` op inside a `draw {}`) is the same granularity as a
signal subscription.

## Solid's signals — the actual machinery

A `createSignal` produces:

- A getter closure that, when called, registers the **current
  observer** (the effect/computation running on the call stack) as a
  subscriber.
- A setter closure that runs all subscribers.

A `createEffect` runs the effect body once, captures the set of
signals read, and re-runs when any of them change.

The data structure under the hood:

- Each signal owns a **subscriber set** (Solid: a flat array).
- Each effect owns a **dependency set** (the signals it read).
- Updates traverse the subscriber set in topological order.

Per-update cost in Solid 1.x:

- Single signal write, no subscribers: ~50ns.
- Single signal write, 1 subscriber: ~150ns.
- Single signal write, 100 subscribers: ~5µs.

These are tight, but every interactive frame may do thousands of
signal writes. The numbers add.

## Char (custom framework) — what to keep, what to change

The framework README commits to keeping Solid's mental model and
swapping the runtime. Implementation choices that matter for
performance:

### 1. Replace closures with structs

Solid's signal is a closure pair: `(getter, setter)`. Closures in JS
are real objects (~80 bytes overhead). In Char-on-QuickJS, with no
ICs, the closure call is also a hashtable lookup for the captured
state.

Char should expose the same API but **lower it at Babel time** to
typed integer IDs. `signal(0)` becomes `__sig_create(initial=0)`
returning an integer. `s()` becomes `__sig_read(id)`. `s(n)` becomes
`__sig_write(id, n)`.

The Rust side stores signals in a `SlotMap<SignalId, SignalData>`.
Each operation is an integer-indexed array access.

Effect: ~20–50ns per operation, vs Solid's ~50–150ns. A meaningful
2–3× win on the reactive hot path.

### 2. Pack signal data

A `SignalData` should be:

```rust
struct SignalData {
    value: TaggedValue,         // 8B NaN-boxed
    subscribers: SmallVec<[EffectId; 4]>, // inline up to 4
    flags: u8,
}
```

Most signals have 0–3 subscribers. `SmallVec` keeps the common case
on the slab, no heap traffic. With slab + smallvec, signal create +
read + write + drop is ~40ns total amortized.

### 3. Effect scheduling — the lanes question

The roadmap proposes per-vsync snapshot batching plus possibly
React-style lanes. The recommendation:

- **Phase 1: per-vsync batch.** Every signal write enqueues a
  rerun of its subscribers; the dirty set is drained at frame start.
  Simplest, fastest steady state.
- **Phase 2: input lane.** User input (key, mouse, touch) needs sub-
  16ms latency. Lift its effects out of the per-vsync batch and run
  synchronously for input-derived state.
- **Phase 3: idle lane.** Effects marked low-priority run only if the
  frame budget has slack. Useful for telemetry, prefetch.

Skip React's "transition" lane; it solves a problem (CPU-bound rerenders
across UI tree boundaries) Carbon doesn't have because the renderer is
not a virtual DOM.

### 4. Topological sort vs graph traversal

When effect A depends on derived value B which depends on signal C,
writing C must update B then A in order. Two implementations:

- **Topological sort on each write.** Build a partial order, run.
  Worst case quadratic; typical linear; allocates per write. Solid
  does this lazily — derived values are recomputed only when read,
  flattening the graph.
- **Generation counters.** Each derived has a "valid through generation
  N" timestamp; reads check; recompute only if stale. No
  allocation.

**Use generation counters.** They scale better and avoid the per-write
sort. Salsa (the Rust query system) and Adapton are existence proofs;
Solid's "memo recomputes on read" is the same idea informally.

### 5. Avoiding waterfalls

A cascade of signals that fire in sequence — signal change → effect
runs → effect writes another signal → another effect runs — is a
"waterfall". Each step adds a frame of latency or, if the framework
runs them in one tick, a quadratic blowup.

Char's batch should detect when a write originated from another
write in the same batch, and queue it for the same-frame flush rather
than scheduling a new frame. Solid's `batch()` does this manually;
Char should do it automatically inside its scheduler tick.

### 6. Cleanup ergonomics

Solid `onCleanup` runs when the owning scope tears down. Char can
expand this:

- `onCleanup(fn)` — same as Solid.
- `onPreLayout(fn)` / `onPostLayout(fn)` — frame phases.
- `onPresent(fn)` — after present.
- `onDispose(fn)` — final teardown.

These are all no-cost when nothing registers; they're slots on the
scope struct that may be `None`.

## Scheduler design — frame phases

Carbon's scheduler should expose, per frame:

1. **Drain.** Pull dirty signals and plugin events from cross-thread
   inboxes.
2. **Update.** Run dirty effects in topological order.
3. **Layout.** Run Taffy on changed subtrees.
4. **Post-layout.** Run effects that read measured geometry.
5. **Record.** Build draw lists from changed regions.
6. **Submit.** Hand to the renderer.
7. **Idle.** If budget allows, run idle-priority work.

This is essentially Flutter's `SchedulerBinding` shape, adapted to
Char's needs. The roadmap (01.A option 2) calls for two-tier
scheduling — engine collects, UI loop applies. That fits naturally:
the "Drain" phase reads from a per-vsync snapshot the engine produced.

## Cross-thread reactivity

Plugin signals (`native signal cpu = sysinfo::cpu`) update from
arbitrary threads. The scheduler model:

1. **Engine thread coalesces** updates into a `HashMap<SignalId, Value>`
   per frame, replacing duplicates.
2. **UI thread drains** the map at frame start.
3. **Updates apply** as if they were local writes — they trigger the
   same effect re-runs.
4. **No back-channel.** Plugins push values; they do not subscribe to
   UI signals. (Workers can read snapshot values; see threading.)

This model:

- Bounds plugin update rate to vsync. A 1000Hz plugin only causes 60
  updates per second on the UI side.
- Eliminates the contention that would arise from cross-thread
  subscriptions.
- Maps perfectly onto the SPSC ring buffer described in chapter 6.

## Memoization overhead

`createMemo(() => derive(...))` builds a derived signal with a cached
last value. The overhead per memo:

- One signal slot (read tracking).
- One closure for the body.
- One last-value cell.

In Char's lowered form, a memo is a typed entry in the same slab as
signals, with a function pointer or compiled bytecode reference to
the body. Cost: ~3 atomic operations to invalidate, one comparison
to check if value changed (skip downstream notifications if
unchanged).

**Equality short-circuiting** — if the new value equals the old, do
not propagate — is a free win. Solid does this. Char should keep it.
Predicate is `Eq`; for `f32`, exact bit equality (NaN handling
requires care).

## Microtask vs raf vs idle

Three places effects can run:

- **Microtask (queueMicrotask):** end of current task. Runs before
  rendering. Use for synchronous "react and re-read" patterns.
- **rAF (requestAnimationFrame):** before next paint. The natural
  home for Char's per-vsync drain.
- **Idle (requestIdleCallback):** when the frame budget has slack.

Carbon should:

- Expose `effect(fn)` as the rAF default.
- Expose `effect.sync(fn)` for microtask (rare; mostly form input).
- Expose `effect.idle(fn)` for low-priority work (telemetry, prefetch).
- Internally, all three feed the same scheduler with different lanes.

## Avoiding allocations in the scheduler

The scheduler's hot path runs every frame. Observe:

- The dirty-effect set should be a reused `Vec<EffectId>` cleared
  per frame, never reallocated.
- The plugin coalescing map should be a reused `HashMap` cleared
  per frame.
- Effect closures should avoid captured environments; if possible,
  generate effect bodies as compiled Rust functions taking the
  reactive context as an argument.

A single allocation in the per-frame scheduler can be a 50ns spike;
50 of them is one missed frame.

## Comparison summary

| | Solid | Char (proposed) | React 18 | SwiftUI | Compose |
|---|---|---|---|---|---|
| Granularity | per signal | per signal | per component | per view | per composable |
| Allocation per signal | yes | slab | n/a | yes | yes |
| Cross-thread | n/a | inbox + drain | no | main-actor only | snapshot |
| Lanes | no | input + idle (later) | full | no | priority |
| Layout in graph | no | postLayoutEffect | layout effect | yes | yes |
| Memo equality | yes | yes | yes (memo) | yes | yes |
| GC pressure | medium | low | medium | low | medium |

## Recommendations, ranked

1. **Lower Char signals to integer IDs at Babel time; back with
   slab in Rust.** ~3× win over closure-based Solid. Effort: M.
2. **Per-vsync snapshot drain from a single MPSC inbox.** Effort: M.
3. **Generation-counter dependency tracking** (instead of per-write
   topological sort). Effort: M.
4. **Equality short-circuit in `set()`.** Effort: trivial.
5. **Reuse all scheduler arrays/maps frame-to-frame; never alloc on
   the hot path.** Effort: ongoing discipline.
6. **Three lanes: input, default, idle.** Effort: M.
7. **postLayoutEffect API; integrate Taffy as a phase, not a side
   effect.** Effort: M (covered in chapter 8).

What to defer:

- React-style transition lane.
- Full-graph topological scheduler. Generation counters subsume it.
- Custom JS reactive runtime in QuickJS internals. The Rust side is
  the right home.
