# Lane-aware scheduler

This file assumes the layer-on-Solid choice in `solid-vs-char-decision.md`. If that flips to "replace Solid with Char," the work below moves into the Char kernel directly and stops being a wrapper; the lane semantics stay the same either way. The wrapper version is described here because the wrapper is the harder version — it's what the work actually looks like under the cheaper-default decision.

The headline: Solid's effect scheduler is not lane-aware. There is one queue. Every effect goes into it. Drains happen on microtask after a write. That's the default and it's been adequate for Solid's web-DOM use case because the browser's compositor handles frame-phase ordering downstream of Solid's effects — the browser doesn't paint until requestAnimationFrame has fired and any layout-touching mutations have settled. We don't have a browser compositor. We have tiny-skia, Taffy, our own paint loop, and a vsync source. The framework has to do the frame-phase ordering itself.

## What "lanes" means in carbon

Five lanes, drained in this order each frame:

```
host fires "frame tick" (vsync-aligned)
   │
   ▼
┌──────────────────────────────────────────────────────────┐
│ 1. drain coalesced slot   (native-signal merges)          │
│ 2. lane: input            (gestures, keyboard reactions)  │
│ 3. lane: normal           (most user effects)             │
│ 4. lane: layout           (effects that write layout)     │
│ 5. host.requestLayout()   → engine performs Taffy         │
└──────────────────────────────────────────────────────────┘
        ...engine performs Taffy on dirty subtrees...

host fires "post-layout" signal
   │
   ▼
┌──────────────────────────────────────────────────────────┐
│ 6. lane: post-layout      (useBox consumers, scroll, focus)│
│ 7. host.requestPaint()    → engine paints                 │
│ 8. lane: idle             (work within remaining budget)  │
└──────────────────────────────────────────────────────────┘
```

Each lane drains until empty before the next one runs. An effect in lane N that schedules another effect in lane N keeps the same drain busy until the queue empties — this is the legitimate "convergent loop" pattern, capped at 64 reruns per drain to prevent runaway loops. An effect in lane N that schedules an effect in lane N+1 enqueues to that lane for this frame's turn. An effect in lane N that schedules an effect in lane N-1 — i.e. an effect in the post-layout lane that schedules a normal-lane effect — gets queued for *next* frame. We don't rewind phases; the cost of attempting that is layout-thrash flicker, which is exactly what the lane structure exists to prevent.

## Why each lane

**`input`.** First response to a gesture or keyboard event. The latency budget here is sub-frame: a click should produce a visible reaction in the same frame. Effects in this lane are typically short-running (set a hover state, update a selection, capture a pointer). They run before normal-lane effects so that input-driven state cascades reach normal effects in the same frame.

**`normal`.** The bulk of reactive work. The default for `createEffect` if no lane is specified. Most user code lives here. Effects may write any state, read any state, schedule other effects.

**`layout`.** Effects that write to layout-affecting style based on previous-frame measurements. The classic case: "this card's height should equal its sibling's height, after that sibling has been measured." A layout effect reads the measured height (from a `useBox` accessor that was updated post-layout last frame) and writes a height to its own node. The write happens before this frame's `requestLayout`, so the engine sees the new value and lays out with it.

**`post-layout`.** Effects that *read* freshly measured geometry from the engine. `useBox` consumers, scroll-into-view logic, focus tracking, intersection-style observers if we ever ship them. These run *after* Taffy has produced new measured values for dirty subtrees but *before* the engine paints. Reading measured geometry before this lane runs returns last frame's values; reading after returns this frame's.

**`idle`.** Best-effort work that should pause under load. Telemetry batches, prefetches, log shipping, anything where missing a frame is fine. The scheduler runs idle effects only if the frame budget has remaining slack — the rough rule is "if total frame time is under 10 ms, run idle effects until budget is exhausted or the queue is empty." A frame already under load skips the idle lane entirely.

## Why a wrapper, not a fork

Solid 1.x's effect scheduler is a microtask-driven queue. The internal API (`runEffects`, `scheduleEffect`, the queue object itself) is module-private. We don't get to replace it cleanly. What we can do is interpose at the *caller* — wrap `createEffect` in our package, return a wrapped Effect, route the call to our own queue, and either bypass Solid's scheduler entirely or batch-call it from our drain.

The shape:

```ts
// solid-carbon-runtime/scheduler.ts (sketch)
export function createEffect(fn, opts = {}) {
  const lane = opts.lane ?? "normal";
  const wrappedFn = () => {
    // Reads inside fn track via Solid's normal mechanisms.
    // Writes inside fn schedule effects via our wrapped createEffect.
    return fn();
  };
  if (lane === "normal") {
    // Fast path: behave like Solid.
    return solidCreateEffect(wrappedFn);
  }
  // Slow path: register with our scheduler, defer the first run, route
  // dependency-change-triggered runs through our drain.
  const handle = registerLanedEffect(lane, wrappedFn);
  return handle;
}
```

The "register with our scheduler" path uses Solid's internals where it can: we still want Solid's dependency tracking, Solid's cleanup ordering, Solid's diamond-glitch resolution. What we add is *when the effect runs*. The bridge is a custom `setEffectQueue`-shaped hook (Solid 1.7+ has `getOwner`/`runWithOwner`/manual scheduling primitives that make this tractable; before that, it would require monkey-patching that we explicitly do not want to commit to).

## The seam with Solid's internals

This is the load-bearing technical risk of the layer-on-Solid choice. We need three integration points:

1. **Custom effect queue.** Solid lets us schedule effects ourselves via `runWithOwner` and manual `untrack`/effect manipulation. Effects we create through our wrapper *don't* go through Solid's default queue; they're held in our own per-lane priority queues. When a dependency changes, Solid's notification path calls into our wrapper, which enqueues into the right lane.

2. **Scheduler ownership of the frame tick.** Our scheduler owns the frame loop. Solid's microtask-driven default is disabled for our wrapped effects. Solid's *unwrapped* effects — anything inside Solid itself, anything in third-party Solid libraries — still use the microtask queue, which fires during a frame just fine. We don't break those; we just don't route our own effects through them.

3. **Cleanup-ordering preservation.** Solid's cleanup-ordering rules are subtle and correctness-critical. When our wrapped effects re-run, we need to fire the previous run's cleanup *before* the new run starts. Solid does this internally via `cleanNode`. Our wrapper needs to call that or replicate its semantics.

The risk: each of these integration points depends on either documented Solid APIs (which are stable) or internal APIs (which might change in a Solid 1.x dot release). We've prototyped the wrapper concept in a small standalone test and it's tractable, but a real implementation will discover edges.

If the seams turn out to be too fragile, we have three escape hatches:

- **Vendor a fork of Solid's scheduler.** Pin one specific version of Solid's effect-queue code, copy it into our package, and own its updates. Adds maintenance burden but eliminates the seam-fragility risk.
- **Ship Char.** Replace the framework entirely (Option B in `solid-vs-char-decision.md`). Removes Solid; removes the seam.
- **Reduce lane scope.** Ship only the post-layout lane and the idle lane (the two that genuinely need coordination with the engine), drop input/normal/layout as separate things. Less precise scheduling but a much smaller seam.

## Frame-phase coordination with the renderer

The lane structure assumes the engine emits two signals per frame: a "frame tick" at vsync (or close to it; the exact moment depends on platform-specific scheduling) and a "post-layout" signal after Taffy has run. Today the engine emits one per-frame signal. We need to add the post-layout signal as part of this work.

The shape on the engine side: after `paint::layout(scene)` returns and before `paint::draw(scene)` is called, fire a post-layout callback that the framework subscribes to. The callback synchronously drains the post-layout lane. Then the engine paints. This adds one synchronous callback per frame; the cost is on the order of microseconds.

We also need a way for effects in the layout lane to *trigger* a layout pass that might not otherwise happen. If no nodes are dirty, the engine can skip Taffy entirely (idle-frame fast path). But a layout-lane effect that writes a style needs to *make* the node dirty so Taffy runs. The mark-dirty path is already in the engine for normal style writes; layout-lane effects use the same path. The lane structure is purely about *ordering*, not about forcing layout to happen.

## Coalesced slot (drain phase 1)

Native signals — values arriving from plugin threads — are a special case. They need to coalesce by signal ID so that 60 plugin updates per second collapse to one apply per frame. Coalescing happens in a slot that's drained *before* any lane runs. See `cross-thread-signals.md` for the slot's implementation; the scheduler's job is to drain it at frame start.

Conceptually:

```
frame tick
  ↓
1. drain coalesce slot     (apply latest value of each native signal)
2. lane: input             (effects already scheduled by user input)
3. lane: normal
4. lane: layout
5. requestLayout           → engine
6. lane: post-layout       (after engine emits post-layout)
7. requestPaint            → engine
8. lane: idle              (if budget allows)
```

The coalesce drain runs first because it's the source of "outside" data — a native-signal apply might cascade into normal-lane effects that depend on it. If we drained coalesce after normal lanes, those cascades would be deferred to the next frame, adding a frame of latency to plugin-driven updates.

## Starvation prevention

A pathological effect (one that re-schedules itself indefinitely) can lock a lane forever. The scheduler caps reruns per drain at 64 per effect. On overflow:

- Log via the host (`level=error`) with the effect's `name` if set.
- Drop the effect for the rest of this drain.
- The effect remains subscribed; it will re-arm on the next genuine dependency change.

64 is intentionally generous. A legitimate convergent loop (effect that does a few cascading writes that all settle) typically resolves within 2-4 reruns. 64 gives space for "I have a loop and I'm using a self-referential signal as a counter" without flagging it. It's also low enough that a runaway loop fails fast rather than appearing to hang.

## Lane reordering under saturation

The lane ordering above is the design intent. In practice, lanes can be re-prioritised under load: if the queue for lane N is empty but lane N+1 has work, we don't sit on lane N waiting for something that will never come. More importantly, if a single lane is saturated (e.g. a 200 ms layout-lane effect), subsequent lanes still run — we don't refuse to paint just because one effect is slow.

The scheduler reserves the right to deviate from strict lane ordering "in pathological cases," language matching the Char spec. In practice, deviation should be rare. A reactive system whose scheduling is ad-hoc is harder to debug than one whose scheduling is strict.

## Comparison to other systems

**Solid's default scheduler.** One queue. Microtask-driven. Effects fire after the writing task ends. No frame-phase awareness. Works because the DOM compositor handles frame ordering downstream.

**React 18's lanes.** React has 31 lanes (yes, really) used internally to model concurrent rendering, transitions, hidden content, and so on. The lanes are exposed to user code only as `startTransition` and `useDeferredValue`. Our 5 lanes are a much simpler model — we don't have time-slicing, we don't have transitions, we don't render across frame boundaries. The names overlap (we both have "input" and "idle") but the semantics are different: React lanes are about *priority*, ours are about *frame-phase ordering*.

**Flutter's SchedulerBinding.** Closest analog. Flutter has `Phase.idle`, `Phase.transientCallbacks`, `Phase.midFrameMicrotasks`, `Phase.persistentCallbacks`, `Phase.postFrameCallbacks`. The mapping to ours: `transientCallbacks` ≈ our input/normal lanes, `persistentCallbacks` ≈ our layout/post-layout, `postFrameCallbacks` ≈ our idle. The shape is the same: discrete phases, drained in order, anchored to vsync. Flutter has been on this shape for years and it works.

**SwiftUI.** Schedules updates around vsync but exposes very little control to user code. The scheduler is opaque. Our model is closer to Flutter's explicit phases.

**Compose.** Recomposition runs on the main thread, anchored to choreographer (Android's vsync). Lanes don't exist as a concept; priorities exist via `LaunchedEffect` dispatchers, which is more like our coalesce policies than our lanes.

The pattern: frameworks targeting native rendering tend to expose explicit frame phases. Frameworks targeting the DOM tend to defer frame phasing to the browser. We're native-targeting; we follow Flutter's playbook.

## Tracy zones for visibility

Per `02-binary-size-and-cold-start/tracy-instrumentation.md`, the scheduler emits Tracy zones for each lane drain plus the coalesce slot:

```rust
// in framework runtime → host bridge
let _zone = tracy_client::span!("frame: drain coalesce");
// ...
let _zone = tracy_client::span!("frame: lane input");
// ...
let _zone = tracy_client::span!("frame: lane normal");
// ...
let _zone = tracy_client::span!("frame: lane layout");
// ...
let _zone = tracy_client::span!("frame: requestLayout");
// ...
let _zone = tracy_client::span!("frame: lane post-layout");
// ...
let _zone = tracy_client::span!("frame: requestPaint");
// ...
let _zone = tracy_client::span!("frame: lane idle");
```

This is the verification mechanism for "the lanes do what they claim." Without Tracy, we have no way to confirm that post-layout effects fire after Taffy and before paint; we'd be guessing. With Tracy, a single capture during a kitchen-sink demo shows the lane ordering and rules in or out whether the wrapper's coordination with Solid's queue is preserving the order we want.

The zones also become useful for debugging real apps. A user reports "my `useBox` consumer is reading stale data" — we ask for a Tracy capture, see whether the post-layout lane fired before their effect, and we have a one-step diagnosis instead of a debugging marathon.

## Effort estimate

Phased work:

- **Phase 1: scheduler skeleton.** Build the per-lane queue infrastructure, the frame-tick subscription, the coalesce-slot drain. No Solid integration yet — just a standalone scheduler that can be tested with a mock effect queue. About 1 week.
- **Phase 2: Solid wrapper.** Wrap `createEffect` to support the `lane` option. Route lane'd effects through our queue; let normal-lane effects fall through to Solid's default. About 1.5 weeks. The risk concentration is here.
- **Phase 3: engine post-layout signal.** Add the post-layout callback to the engine; subscribe the framework. About 0.5 weeks (it's a small change in the engine's frame loop).
- **Phase 4: Tracy zones.** Wire up the zones described above. About 0.5 weeks.
- **Phase 5: tests and stabilization.** Frame-ordering tests, starvation tests, lane-saturation tests. About 1 week.

Total: 4-5 person-weeks. The risk is concentrated in Phase 2; if Solid's seam turns out to be more fragile than the prototype suggested, this could double.

## What can go wrong

**Solid's internals shift in a dot release.** Mitigation: pin the Solid version in our package's peer-dependency. Test against the next minor each time it ships.

**Our wrapped effects don't preserve cleanup ordering correctly.** Mitigation: a thorough test suite focused specifically on cleanup ordering, including diamond patterns, parent-child cleanup races, and effects-creating-effects.

**Lane ordering looks right in tests but wrong in production.** Mitigation: Tracy zones in CI, golden-file traces from the kitchen-sink demo.

**The post-layout signal fires at the wrong time.** Mitigation: add it as a Tracy zone too; verify by visual inspection of a single frame's flame graph.

**A user discovers they need a sixth lane (e.g. a "pre-paint" lane that fires after post-layout but before request-paint).** This has come up in other native frameworks (SwiftUI's `onChange(of: x, perform:)` has subtle timing nuances). Mitigation: design lanes as additive — the framework reserves the right to insert new lanes between existing ones in a future minor release. The lane API takes a string, not an enum, so adding lanes doesn't break existing code.

## What this enables

Once lanes are wired up:

- `useBox` becomes correct (it reads in the post-layout lane; values are always current). See `reactive-primitives.md`.
- Plugin signals coalesce predictably (drained at frame start). See `cross-thread-signals.md`.
- Per-style-key effects don't fight each other across the layout-lane boundary. See `style-bind-layer.md`.
- Idle work (telemetry, prefetch) actually pauses under load — currently with Solid's default scheduler, idle work runs whenever a microtask fires, which is "whenever," and there's no way to back off.
- Frame-budget reasoning becomes possible. We can say "input lane should be under 2 ms" and have a tool (Tracy) that verifies it.

## Open sub-questions

1. **Does a `pre-paint` lane between post-layout and requestPaint earn its keep?** The use case is "react to the just-computed layout before the engine paints." Most cases that want this can use post-layout. Adding a sixth lane is cheap to specify; we'd add it if a real workload demanded it. v1 ships with five.

2. **How do we let app code introspect the current lane?** Sometimes user code wants to know "am I currently in the layout lane?" — for example, to assert that a particular write only happens in that lane. Probably ship `getCurrentLane(): Lane | null`, but it's not v1-critical.

3. **Should lanes be configurable at the per-effect or per-component level?** Today the API is per-effect (`createEffect(fn, { lane: "post-layout" })`). A per-component default (e.g. "all effects in this component default to idle lane") might be useful for telemetry-style components but is rarely needed. Ship per-effect for v1; revisit if user pain emerges.

4. **What happens if an idle effect would push the frame over budget?** Today the idle lane runs effects one at a time until budget exhausts. A long-running idle effect that doesn't yield could blow the budget by itself. We could time-slice (yield mid-effect) but that requires user-level cooperation we don't currently have. v1 lets idle effects run to completion even if they overshoot; a later phase could add a yield primitive.

5. **Is the coalesce drain its own lane, or a phase that's always implicit?** Today it's an implicit phase before lane 1. Treating it as a lane (with the same `enqueueCoalesced` API exposed to user code) might unlock use cases beyond native signals — e.g. "rate-limit this user-driven write to once per frame." Defer until a real use case shows up.

These don't block the layer-on-Solid choice; they are details that resolve as the wrapper takes shape.
