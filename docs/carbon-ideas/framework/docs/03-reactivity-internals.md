# Reactivity Internals

The kernel lives in `core/src/reactivity/internals.ts`. This doc walks
the algorithm and explains why.

## Data shape

Every reactive cell — signal, derive, effect — is a `Computation`:

```ts
interface Computation<T> {
  kind: SIGNAL | DERIVE | EFFECT;
  state: CLEAN | POSSIBLY_STALE | STALE | DISPOSED;
  value: T;
  fn: (() => T) | null;        // null for signals
  cleanup: (() => void) | null;
  sources: Computation[] | null;       // who I read
  observers: Set<Computation> | null;  // who reads me
  equals: ((a: T, b: T) => boolean) | null;
  lane: Lane;
}
```

The graph is a DAG of these nodes connected by `sources` (forward
edges) and `observers` (inverse edges).

## States — why four

```
        CLEAN
        / |\ \
       /  | \ \
      v   |  \  v
  POSSIBLY_STALE   STALE
              \   /
               v v
             (recompute)
               |
               v
             CLEAN
```

`CLEAN`: value is current.

`STALE`: a direct source actually changed. We must re-execute on next
read or scheduler drain.

`POSSIBLY_STALE`: a transitive ancestor *might* have changed. Whether we
have actually been invalidated depends on whether any closer ancestor
short-circuited via `equals`. We resolve by walking the parent chain on
read (the "pull" half).

`DISPOSED`: tomb-stoned, observer edges severed but value retained so
late readers don't crash.

Why four and not just two (Vue1-style "dirty/not-dirty"):

- We need *transitive* tracking (push) so we know when to schedule.
- We need *lazy validation* (pull) so we don't re-execute derives whose
  shared ancestors short-circuited.
- Combining both into one bit forces either eager recompute (re-runs
  derives whose `equals` would have spared them) or eager pulling (turns
  every signal write into an O(reachable) walk).

This is the same model Solid 1.x adopted; it's a minimum viable design
for glitch-free fine-grained reactivity.

## Tracking — how reads attach to readers

The active observer is on a TLS-like stack — a module-local
`currentObserver`. Every `readValue(node)` call:

1. validates the node if not CLEAN;
2. appends the node to the current observer's per-run sources buffer
   (deduped via linear scan — typical fan-in is < 10);
3. returns the value.

At the end of the observer's body, `reconcileSources` diffs the new
sources buffer against the previous list and patches the inverse-edge
`Set<Computation>` on each affected source.

The reconcile is the hot path; we optimise it three ways:

- A pointer-equal fast path skips diffing entirely when the same sources
  were read in the same order. This is by far the common case for a
  steady-state effect.
- The per-run buffer is reused (shared module-local) so we don't
  allocate on every effect run.
- `observers` is a Set, not an Array, because patches are O(adds + dels)
  rather than O(N).

## Writes — push as marking, not as recomputation

`writeSignal(node, next)`:

1. equality check — bail if unchanged.
2. Apply the value (eager).
3. For each observer: `markStale(obs, direct=true)`.

`markStale(obs, direct)`:

```
if (obs is DISPOSED) return;
let next = direct ? STALE : POSSIBLY_STALE;
if (next would weaken existing state) return;
obs.state = next;
if (was CLEAN) {
  if (obs is EFFECT) scheduler.scheduleEffect(obs, lane);
  else for (each child) markStale(child, false);
}
```

Two points worth flagging:

- **We don't recompute derives eagerly.** A derive becomes
  POSSIBLY_STALE; it recomputes on next read or when an effect that
  pulls it runs. This is what makes diamond updates run downstream
  computations once.
- **Effects are scheduled, not run.** A signal write inside a
  user-handler queues an effect; we never re-enter user code from the
  write path. This keeps `signal.set` infallible and the graph state
  consistent across nested writes.

## Diamond example

```
       a
      / \
     b   c
      \ /
       d  (effect)
```

- `b = derive(() => a() * 2)`
- `c = derive(() => a() + 1)`
- `d = effect(() => console.log(b(), c()))`

When `a.set(...)`:

1. Direct observers `b` and `c` are marked STALE.
2. Both have observer `d`; `d` is marked POSSIBLY_STALE (twice — the
   second mark is a no-op because `next < prev`).
3. `d` is an effect → scheduler enqueues it.
4. Next drain runs `d`. Inside `d`, reading `b()` goes to validate(b),
   which is STALE → recompute b. Then reading `c()` goes to validate(c),
   STALE → recompute c. `d` runs **once**, sees consistent values, and
   writes them to the engine.

No glitch (intermediate value with stale b, fresh c). No double work.

## Equality and short-circuiting

The `equals` callback fires in two places:

- On signal write: if `equals(prev, next)`, bail before notifying.
- On derive recompute: after the body runs, if `equals(oldValue,
  newValue)`, the derive is CLEAN but its observers stay POSSIBLY_STALE
  → next time they validate they walk up and find no change.

That second case is what saves diamond consumers from spurious work
when a shared input changed but the per-branch outputs happen to
coincide.

## Cleanup ordering

Effect cleanup runs **before** the body re-runs. The body may then
register new resources; if it throws, the prior cleanup already ran (no
leaked subscription).

On dispose:

1. `state = DISPOSED`
2. cleanup (if any)
3. unlink from each source's `observers` set
4. fire scope-attached dispose hook

Observer edges are **not** unlinked from this node's observers — the
observers can still pull our last value. This matches our "reads of
disposed return last value" policy and avoids requiring observers to
re-validate when an upstream goes away.

## Errors

The kernel never `throw`s out of a notification. Anything caught
synchronously calls `propagateErrorToBoundary(err)` which walks the
scope chain looking for an `__errorBoundary` marker. See
[`07-lifecycle.md`](./07-lifecycle.md) on the boundary semantics.

A `runComputation` whose body throws marks the node CLEAN (so we don't
spin the scheduler) and lets the boundary render the fallback. The
graph is left consistent — the source list is whatever the body wrote
before throwing, which is acceptable: the next run will rebuild it.

## Why not pure pull?

Pure pull (Vue 1, Knockout) re-runs every potentially-affected
computation on every read of the consumer. Diamond inputs cause double
work, deeply-nested derives are O(depth) per read, and the resulting
performance profile is invisible to the framework. The push half lets
the scheduler enqueue exactly the work that's needed and stops at the
first short-circuited boundary.

## Why not pure push (à la S.js)?

Pure push runs derives eagerly when an ancestor changes. If a derive's
output equals its previous output, you've still done the work. Lazy
derives skip work whose result is unobserved.

The downside of laziness: a derive used only by another derive can pile
up multiple levels of staleness without anyone running them. We
mitigate by having effects pull through the chain on next drain — the
work happens at most once per frame.

## Cycle handling

A cycle (effect A reads signal X; effect A writes signal X) shows up as
the same effect being scheduled inside its own drain. The scheduler
caps re-runs per drain at 64; on overflow it logs an error and drops
the effect for that drain. The next frame can re-arm it.

This is intentionally a soft failure: hard failure would brick the UI
on a single bad effect. The 64-runs ceiling is high enough that
legitimate "reads my own value to compare-and-update" patterns work
fine, low enough that runaway loops fail fast.
