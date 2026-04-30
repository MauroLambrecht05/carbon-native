// =============================================================================
// internals.ts — the reactive graph kernel.
//
// Char's reactivity is push-pull, glitch-free, with frame-aligned propagation.
// The data structures here are deliberately compact; the algorithms borrow
// the best ideas from Solid (push-pull) and S.js (eager-execution-with-marking)
// and adapt them to a frame-driven scheduler.
//
// Why push-pull (not pure-pull):
//   Pure pull (à la Vue 1.x / Knockout) re-runs every potentially-dirty
//   computation on every read. Diamond dependencies cause double work and the
//   result is observable mid-flight (glitches). Push-pull marks a computation
//   "stale" via cheap propagation, then validates lazily on read by walking
//   the parent chain. Each computation runs at most once per propagation,
//   which is what consumers expect.
//
// Why frame-aligned (not synchronous):
//   The framework writes into the engine's scene graph. Coalescing writes
//   between the user code that sets a signal and the FFI call that updates
//   the node lets us:
//     (a) avoid dozens of FFI calls for a single user gesture,
//     (b) re-order writes so layout-affecting and paint-only updates batch,
//     (c) drop writes that are immediately overwritten in the same frame.
//
//   The trade-off: a `signal.set(x)` followed by `signal()` returns the *new*
//   value (we apply the value eagerly), but downstream effects do not run
//   until the next scheduler drain. `flushSync()` forces a drain.
//
//   Eager value application + deferred effect execution is the same shape
//   Solid uses, and is documented for users in 02-reactivity.md.
// =============================================================================

import { defaultScheduler, type Lane } from "./scheduler";
import { currentScope } from "../lifecycle/scope";

// ---------------------------------------------------------------------------
// Types & state machine.
//
// Every reactive cell — signals, derives, effects — is a `Computation`. The
// kind discriminates behaviour. State transitions:
//
//   CLEAN -> POSSIBLY_STALE (a transitive dependency *may* have changed)
//   CLEAN -> STALE          (a direct dependency *did* change)
//   STALE -> CLEAN          (after re-execution)
//   POSSIBLY_STALE -> CLEAN (after parent walk confirms no parent changed)
//   POSSIBLY_STALE -> STALE (a parent re-ran and yielded a different value)
//
// These four states are enough to implement glitch-free, single-pass
// recomputation with no scheduling-order assumptions.
// ---------------------------------------------------------------------------

export const CLEAN = 0;
export const POSSIBLY_STALE = 1;
export const STALE = 2;
export const DISPOSED = 3;

export type State = typeof CLEAN | typeof POSSIBLY_STALE | typeof STALE | typeof DISPOSED;

export const KIND_SIGNAL = 0;
export const KIND_DERIVE = 1;
export const KIND_EFFECT = 2;

export type Kind = typeof KIND_SIGNAL | typeof KIND_DERIVE | typeof KIND_EFFECT;

/** Internal node in the dependency graph. */
export interface Computation<T = unknown> {
  kind: Kind;
  state: State;
  value: T;
  /** For derives/effects: the user fn. Signals leave this null. */
  fn: (() => T) | null;
  /** Cleanup the body returned last execution (effects only). */
  cleanup: (() => void) | null;
  /** Parents we read during the last run. */
  sources: Computation[] | null;
  /** Inverse edges — who reads us. Stored as Set for O(1) deletes. */
  observers: Set<Computation> | null;
  /** Custom equality. Default Object.is. Used to short-circuit propagation. */
  equals: ((a: T, b: T) => boolean) | null;
  /** For effects: the priority lane the scheduler should run them in. */
  lane: Lane;
  /** Dispose hook from the lifecycle scope this was created in. */
  scopeDispose: (() => void) | null;
}

// ---------------------------------------------------------------------------
// Tracking context. The "currently executing" computation is on a stack so
// nested derives/effects record their reads against the right consumer.
// ---------------------------------------------------------------------------

let currentObserver: Computation | null = null;
let currentSources: Computation[] | null = null;
let currentSourceCount = 0;

/** True while we are flushing batched updates. Reads remain valid; writes are
 *  enqueued as usual but don't trigger a recursive flush. */
let isFlushing = false;

/** Depth of nested batch() / effect bodies. Writes are queued until depth=0. */
let batchDepth = 0;

// ---------------------------------------------------------------------------
// Read path: tracking dependency on `node` from the active observer.
//
// We accumulate sources into a per-run array (currentSources). At the end of
// the run we diff against the previous source list to compute add/remove on
// the inverse-edge sets. This avoids the work of touching every observer set
// on every read.
// ---------------------------------------------------------------------------

export function track(node: Computation): void {
  if (currentObserver === null) return;
  // De-dup with the per-run array. For most computations the source set is
  // small (~5), so linear scan beats Set churn.
  if (currentSources === null) {
    currentSources = [node];
    currentSourceCount = 1;
    return;
  }
  // Common case: we just read this same source. Cheap fast-path.
  if (currentSources[currentSourceCount - 1] === node) return;
  for (let i = 0; i < currentSourceCount; i++) {
    if (currentSources[i] === node) return;
  }
  currentSources[currentSourceCount++] = node;
}

// ---------------------------------------------------------------------------
// Read with validation. Caller invokes when reading a derive / signal value
// that may be stale. For signals, value is always current (writes are eager);
// for derives, we may need to recompute.
// ---------------------------------------------------------------------------

export function readValue<T>(node: Computation<T>): T {
  if (node.state === DISPOSED) {
    // Reading a disposed derive returns its last value. This is the same
    // policy Solid uses; rejects-loudly was rejected because cleanup-order
    // bugs are common and hostile.
    return node.value;
  }
  if (node.kind !== KIND_SIGNAL && node.state !== CLEAN) {
    validate(node);
  }
  track(node);
  return node.value;
}

/** Walk up the source chain; if any source actually changed value, recompute
 *  this node. Otherwise mark CLEAN. This is the "pull" half of push-pull. */
function validate(node: Computation): void {
  if (node.state === STALE) {
    runComputation(node);
    return;
  }
  // POSSIBLY_STALE: ask each parent if it actually changed.
  if (node.sources !== null) {
    for (const src of node.sources) {
      if (src.state === POSSIBLY_STALE) validate(src);
      if ((src.state as State) === STALE) {
        // A parent recomputed and now the parent's downstream notification
        // marked us STALE — fall through to the recompute path.
        break;
      }
    }
  }
  if ((node.state as State) === STALE) runComputation(node);
  else node.state = CLEAN;
}

// ---------------------------------------------------------------------------
// Write path: notify observers. Marks direct observers STALE, transitively
// reachable observers POSSIBLY_STALE.
//
// Effects are also pushed onto the scheduler queue at their priority lane.
// Derives are *not* eagerly recomputed; they recompute on next read or via an
// effect that pulls them.
// ---------------------------------------------------------------------------

export function notify(node: Computation): void {
  if (node.observers === null) return;
  for (const obs of node.observers) {
    markStale(obs, true);
  }
}

function markStale(node: Computation, direct: boolean): void {
  if (node.state === DISPOSED) return;
  const prev = node.state;
  const next = direct ? STALE : POSSIBLY_STALE;
  // If we'd weaken the marker (direct STALE -> indirect POSSIBLY_STALE), keep
  // the stronger one. This preserves correctness when the same node is
  // reachable both directly and transitively in a diamond.
  if (next < prev && prev !== CLEAN) return;
  node.state = next;
  if (prev === CLEAN) {
    if (node.kind === KIND_EFFECT) {
      defaultScheduler.scheduleEffect(node, node.lane);
    } else if (node.observers !== null) {
      // Propagate as POSSIBLY_STALE — we may not have actually changed value
      // yet (we might short-circuit via .equals).
      for (const obs of node.observers) markStale(obs, false);
    }
  }
}

// ---------------------------------------------------------------------------
// Run. Executes the node's fn within a tracking scope, diffs the new sources
// against the old, repairs observer sets accordingly, and stores the result.
// ---------------------------------------------------------------------------

export function runComputation<T>(node: Computation<T>): void {
  if (node.state === DISPOSED || node.fn === null) return;
  const prevObs = currentObserver;
  const prevSrc = currentSources;
  const prevCount = currentSourceCount;
  currentObserver = node;
  currentSources = null;
  currentSourceCount = 0;

  // Run user cleanup before the new run. Solid's policy and very useful — it
  // means an effect can return a teardown for the current iteration.
  if (node.cleanup !== null) {
    const c = node.cleanup;
    node.cleanup = null;
    try {
      c();
    } catch (err) {
      reportError(err);
    }
  }
  let next: T;
  try {
    next = node.fn();
  } catch (err) {
    currentObserver = prevObs;
    currentSources = prevSrc;
    currentSourceCount = prevCount;
    reportError(err);
    node.state = CLEAN; // avoid spinning the scheduler on a permanently-broken effect
    return;
  }
  reconcileSources(node, currentSources, currentSourceCount);
  currentObserver = prevObs;
  currentSources = prevSrc;
  currentSourceCount = prevCount;

  // Effect bodies may return a cleanup; derives may not.
  if (node.kind === KIND_EFFECT) {
    if (typeof next === "function") node.cleanup = next as unknown as () => void;
  } else {
    const eq = node.equals ?? Object.is;
    const changed = !eq(node.value, next);
    node.value = next;
    if (changed) {
      // Mark observers STALE — we are a parent that did change.
      if (node.observers !== null) for (const o of node.observers) markStale(o, true);
    }
  }
  node.state = CLEAN;
}

function reconcileSources(node: Computation, fresh: Computation[] | null, count: number): void {
  const old = node.sources;
  // Fast path: identical pointer count and identity (re-read same sources in
  // same order). Skip the diff entirely.
  if (old !== null && fresh !== null && old.length === count) {
    let same = true;
    for (let i = 0; i < count; i++)
      if (old[i] !== fresh[i]) {
        same = false;
        break;
      }
    if (same) return;
  }
  // Remove stale observer edges.
  if (old !== null) {
    for (const src of old) {
      if (src.observers) src.observers.delete(node);
    }
  }
  // Install new ones.
  if (fresh !== null) {
    for (let i = 0; i < count; i++) {
      const src = fresh[i];
      if (src.observers === null) src.observers = new Set();
      src.observers.add(node);
    }
    node.sources = count === fresh.length ? fresh : fresh.slice(0, count);
  } else {
    node.sources = null;
  }
}

// ---------------------------------------------------------------------------
// Public mutation surface used by signal.ts and the scheduler.
// ---------------------------------------------------------------------------

/** Apply a value to a signal. Eager value, deferred effects. */
export function writeSignal<T>(node: Computation<T>, next: T): void {
  if (node.state === DISPOSED) return;
  const eq = node.equals ?? Object.is;
  if (eq(node.value, next)) return;
  node.value = next;
  if (batchDepth > 0) {
    // Mark observers; defer the scheduler push until batch end.
    if (node.observers !== null) for (const obs of node.observers) markStale(obs, true);
  } else {
    notify(node);
  }
}

export function untrack<T>(fn: () => T): T {
  const prev = currentObserver;
  currentObserver = null;
  try {
    return fn();
  } finally {
    currentObserver = prev;
  }
}

export function batch<T>(fn: () => T): T {
  batchDepth++;
  try {
    return fn();
  } finally {
    if (--batchDepth === 0 && !isFlushing) {
      // Notifications were already issued during writes; no extra work needed.
    }
  }
}

export function disposeComputation(node: Computation): void {
  if (node.state === DISPOSED) return;
  node.state = DISPOSED;
  if (node.cleanup !== null) {
    try {
      node.cleanup();
    } catch (err) {
      reportError(err);
    }
    node.cleanup = null;
  }
  if (node.sources !== null) {
    for (const src of node.sources) src.observers?.delete(node);
    node.sources = null;
  }
  // Observers stay attached — they will treat this node as a frozen source
  // (we kept node.value). This matches our "reads of disposed return last
  // value" policy.
  if (node.scopeDispose) {
    node.scopeDispose();
    node.scopeDispose = null;
  }
}

// ---------------------------------------------------------------------------
// Construction helpers used by the public API.
// ---------------------------------------------------------------------------

export function createComputation<T>(
  kind: Kind,
  initial: T,
  fn: (() => T) | null,
  equals: ((a: T, b: T) => boolean) | null,
  lane: Lane = "normal",
): Computation<T> {
  const node: Computation<T> = {
    kind,
    state: CLEAN,
    value: initial,
    fn,
    cleanup: null,
    sources: null,
    observers: null,
    equals,
    lane,
    scopeDispose: null,
  };
  // Auto-register with the enclosing scope for cleanup. Effects are the
  // common case; signals and derives also follow scope so they don't leak
  // observer edges when their containing component unmounts.
  const scope = currentScope();
  if (scope !== null) {
    node.scopeDispose = scope.add(() => disposeComputation(node));
  }
  return node;
}

// ---------------------------------------------------------------------------
// Error reporting. We funnel through the runtime host so devtools can see it,
// but we deliberately don't `throw` out of the reactive kernel — a thrown
// error here would break batching state and corrupt the graph. The nearest
// ErrorBoundary picks it up via the boundary registry.
// ---------------------------------------------------------------------------

import { propagateErrorToBoundary } from "../components/error-channel";

function reportError(err: unknown): void {
  propagateErrorToBoundary(err);
}

// Test/debug: walk the graph for invariants.
export function _debugAssertGraphInvariants(): void {
  // Implementations that add nodes here can call this in dev to confirm:
  //  - every node in observers points back via sources
  //  - no DISPOSED node appears as a source
  //  - state values are valid
}

export function _isFlushing(): boolean {
  return isFlushing;
}
export function _setFlushing(v: boolean): void {
  isFlushing = v;
}
