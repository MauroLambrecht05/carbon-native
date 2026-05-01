# Scheduler

`core/src/reactivity/scheduler.ts`. Drives all reactive work off the
host's vsync.

## Frame phases

```
host fires "tick"
   │
   ▼
┌──────────────────────────────────────────────────────────┐
│ 1. drain coalesced (native-signal merges, etc.)           │
│ 2. lane: input          (gestures, keyboard reactions)    │
│ 3. lane: normal         (most user effects)               │
│ 4. lane: layout         (effects that influence layout)   │
│ 5. requestLayout()      → engine                          │
└──────────────────────────────────────────────────────────┘
        ...engine performs Taffy layout...

host fires "post-layout"
   │
   ▼
┌──────────────────────────────────────────────────────────┐
│ 6. lane: post-layout    (useBox consumers, scroll-into-   │
│                          view, focus tracking)            │
│ 7. requestPaint()       → engine                          │
│ 8. lane: idle           (work within frame budget)        │
└──────────────────────────────────────────────────────────┘
```

Each lane drains until empty before moving on. An effect in lane `N`
that schedules another effect in lane `N` keeps the same drain busy;
one in lane `N+1` is enqueued for that lane's turn this frame; one in
lane `N-1` is enqueued for *next* frame's turn at that lane (we don't
rewind phases).

## Lane semantics

| Lane | Use for | Default for |
|---|---|---|
| `input` | first response to a gesture / keyboard event | gesture handlers, drag offsets |
| `normal` | the bulk of reactive work | every `effect` unless overridden |
| `layout` | effects that *write* a layout-influencing style | resize-driven sizing tweaks |
| `post-layout` | effects that *read* measured geometry | `useBox` consumers, focus, scroll |
| `idle` | best-effort work that should pause under load | telemetry batches, prefetches |

The lane is a hint, not a contract — the framework reserves the right
to coalesce or re-prioritise if the queue is over-saturated. In
practice, expect strict adherence except in pathological cases.

## Coalescing native signals

Native signals (host events) come in bursts. The scheduler exposes
`enqueueCoalesced(key, fn)` — a key-keyed slot whose callback is
overwritten when re-keyed. The key is `native:<channel>` for native
signals so a 10kHz channel collapses to a single update per frame.

The choice of policy lives at the bridge level
(`reactivity/native-signal.ts`):

- `"latest"`: standard coalescing slot. The fn applies the most recent
  payload at drain time.
- `"all"`: bypass the coalesce slot — apply every value immediately.
  The signal accessor still reports the latest value but every observer
  effect runs once per intermediate value (within scheduler limits).
- `"throttle"`: keep latest, but only apply once per N frames. Useful
  for debug overlays that don't need full rate.

## Starvation prevention

`MAX_EFFECT_RERUNS = 64` per drain per effect. On overflow we log via
the host (`level=error`) and drop the effect for the rest of this
drain. The effect is *not* disposed — it's still subscribed and will
re-arm on the next dependency change.

64 is high enough for legitimate convergent loops (e.g. an effect that
performs a few cascading writes that all settle quickly) and low
enough to fail fast on a runaway.

## Backpressure

Strictly speaking, Char does not implement backpressure — there is no
mechanism by which the scheduler tells producers "slow down". What it
does have is **frame-budget-bounded work**:

- Coalesced bursts collapse to one apply per frame.
- The `idle` lane runs only while frame budget remains.
- The host can pause the frame driver entirely when the window is
  hidden — see visibility section in [`07-lifecycle.md`](./07-lifecycle.md).

If the host wants explicit backpressure (e.g. for plugins streaming
network data), the right place to implement it is in the plugin's
event channel, not the scheduler.

## Outside the host

When no host is installed (test mode without manual flush), the
scheduler falls back to `queueMicrotask`-driven drains: every
`scheduleEffect` enqueues a microtask that runs `flushSync`. This
means `signal.set` followed by an `await null` yields a fully-drained
state, which makes tests easy to write without ceremony.

When a host is attached (`attachToHost`), microtask fallback is
disabled — vsync becomes the only drain trigger. `flushSync()` is
still available as an explicit override.

## flushSync

```ts
flushSync()
```

Drains every lane synchronously, in phase order, but does **not**
trigger `requestLayout` / `requestPaint`. It exists for tests and for
the rare case where you must observe effects before returning control
(e.g. a synchronous boundary with a third-party imperative API). Use
sparingly.

## Comparison with Solid's scheduler

Solid runs effects synchronously at write time, with a small queue for
nested writes. That works on the DOM where every "set element prop" is
cheap and synchronous. Char defers because:

1. Each setter is an FFI call. Coalescing dozens of writes into one
   batch per frame removes O(N) FFI overhead.
2. The engine's commit phase wants a coherent scene description per
   frame. Half-applied frames are wasted GPU work.
3. Native signals (the unique-to-Char primitive) are bursty by nature.

The cost: `signal.set(x); read x;` returns `x` (eager value), but a
chained `effect` does not run until the drain. Users who need
synchronous observation use `flushSync()`.
