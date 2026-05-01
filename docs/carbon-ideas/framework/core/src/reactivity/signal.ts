// =============================================================================
// signal.ts — public reactive primitives.
//
// Three primitives:
//   signal(init)   — settable cell.
//   derive(fn)     — memoised pure computation.
//   effect(fn)     — side-effect that re-runs on dependency change.
//
// Plus utilities: untrack, batch, flushSync.
// =============================================================================

import {
  createComputation,
  readValue,
  writeSignal,
  KIND_SIGNAL,
  KIND_DERIVE,
  KIND_EFFECT,
  disposeComputation,
  untrack as untrackInternal,
  batch as batchInternal,
  runComputation,
  type Computation,
} from "./internals";
import { defaultScheduler, type Lane } from "./scheduler";
import type { Signal, Derived, Effect } from "../types";

// -- signal --------------------------------------------------------------------

export interface SignalOptions<T> {
  /** Equality used to short-circuit propagation. Default Object.is. */
  equals?: ((a: T, b: T) => boolean) | false;
  /** Debug name surfaced in devtools. */
  name?: string;
}

export function signal<T>(initial: T, opts: SignalOptions<T> = {}): Signal<T> {
  const eq: ((a: T, b: T) => boolean) | null =
    opts.equals === false ? () => false : opts.equals ?? Object.is;
  const node = createComputation<T>(KIND_SIGNAL, initial, null, eq);
  const accessor = (() => readValue(node)) as Signal<T>;
  accessor.set = (next: T) => writeSignal(node, next);
  accessor.update = (fn: (prev: T) => T) => writeSignal(node, fn(node.value));
  accessor.subscribe = (fn: (next: T) => void) => {
    const eff = effect(() => {
      const v = accessor();
      untrackInternal(() => fn(v));
    });
    return () => eff.dispose();
  };
  if (opts.name) (accessor as Signal<T> & { __name?: string }).__name = opts.name;
  return accessor;
}

// -- derive --------------------------------------------------------------------

export interface DeriveOptions<T> {
  equals?: ((a: T, b: T) => boolean) | false;
  name?: string;
}

export function derive<T>(fn: () => T, opts: DeriveOptions<T> = {}): Derived<T> {
  const eq: ((a: T, b: T) => boolean) | null =
    opts.equals === false ? () => false : opts.equals ?? Object.is;
  const node = createComputation<T>(KIND_DERIVE, undefined as T, fn, eq);
  // Pre-run once so first read returns a real value without forcing the
  // validate() path. Trades trivial work for one less footgun.
  runComputation(node);
  const acc = (() => readValue(node)) as Derived<T>;
  if (opts.name) (acc as Derived<T> & { __name?: string }).__name = opts.name;
  return acc;
}

// -- effect --------------------------------------------------------------------

export interface EffectOptions {
  /** Scheduler priority. */
  lane?: Lane;
  /** Defer first run to the next frame instead of running synchronously. */
  defer?: boolean;
  name?: string;
}

export function effect(fn: () => void | (() => void), opts: EffectOptions = {}): Effect {
  const node = createComputation<unknown>(
    KIND_EFFECT,
    undefined,
    fn as () => unknown,
    null,
    opts.lane ?? "normal",
  );
  if (opts.defer) {
    defaultScheduler.scheduleEffect(node, node.lane);
  } else {
    runComputation(node);
  }
  return {
    dispose() {
      disposeComputation(node);
    },
  };
}

// -- utilities -----------------------------------------------------------------

export function untrack<T>(fn: () => T): T {
  return untrackInternal(fn);
}

export function batch<T>(fn: () => T): T {
  return batchInternal(fn);
}

export function flushSync(): void {
  defaultScheduler.flushSync();
}

export type { Signal, Derived, Effect } from "../types";

/** Convert any function-or-value into a reactive accessor. Used by the JSX
 *  runtime when wiring props that may or may not be reactive. */
export function asAccessor<T>(maybeFn: T | (() => T)): () => T {
  return typeof maybeFn === "function" ? (maybeFn as () => T) : () => maybeFn;
}

export type ComputationRef = Computation;
