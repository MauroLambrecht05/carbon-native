// =============================================================================
// types.ts — public type surface.
//
// Most concrete behaviour lives in the implementation modules; this file is
// the one developers `import type` from when writing component signatures.
// =============================================================================

import type { NodeHandle } from "./runtime/protocol";

/** A typed handle to a scene-graph node owned by the engine. */
export interface Node {
  readonly handle: NodeHandle;
  destroy(): void;
}

/** A function component: (props) => Node. Returned Node is mounted into
 *  the parent. */
export type Component<P = {}> = (props: P) => Node;

/** Read a signal value; reading inside an effect/derive subscribes. */
export interface Signal<T> {
  (): T;
  set(next: T): void;
  update(fn: (prev: T) => T): void;
  /** Subscribe outside the auto-tracking system. Returns a disposer. */
  subscribe(fn: (next: T) => void): () => void;
}

/** Memoised derived value. */
export interface Derived<T> {
  (): T;
}

/** Disposable effect handle. */
export interface Effect {
  dispose(): void;
}
