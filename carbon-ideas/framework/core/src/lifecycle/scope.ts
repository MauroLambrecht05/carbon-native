// =============================================================================
// scope.ts — lifecycle scopes.
//
// A `Scope` is a disposal owner. Reactive nodes, host subscriptions, mount-
// hook registrations, and child scopes all attach to a scope; disposing the
// scope cleans everything up in LIFO order.
//
// The framework distinguishes scope kinds by *when* they dispose:
//
//   app        — disposed by mount() teardown
//   component  — disposed when the component unmounts
//   frame      — disposed at the end of the current frame
//   pass       — disposed at the end of the current draw/layout pass
//   gesture    — disposed when the gesture ends or cancels
//
// Scopes form a stack-shaped tree. The "current" scope is whatever was last
// pushed; nesting uses runWithScope().
//
// Cleanups run in reverse insertion order. If one throws, we collect the
// error and continue — partial cleanup is better than aborting the rest of
// the disposal chain.
// =============================================================================

export type ScopeKind = "app" | "component" | "frame" | "pass" | "gesture";

let scopeIdSeq = 0;

export class Scope {
  readonly id: number = ++scopeIdSeq;
  readonly kind: ScopeKind;
  readonly parent: Scope | null;
  /** Mount/unmount-style hook arrays, separate from arbitrary cleanups so we
   *  can fire them in the right order at the right times. */
  private cleanups: Array<() => void> = [];
  private mountHooks: Array<() => void> = [];
  private disposed = false;
  /** Context values overridden in this scope. Walk parent chain for lookup. */
  context: Map<symbol, unknown> | null = null;
  /** Per-scope key/value storage (used by boundaries, error channel). */
  meta: Map<string, unknown> | null = null;
  /** Children for tree walking (e.g. visiting all components under a Suspense). */
  children: Set<Scope> | null = null;

  constructor(kind: ScopeKind, parent: Scope | null) {
    this.kind = kind;
    this.parent = parent;
    if (parent !== null) {
      if (parent.children === null) parent.children = new Set();
      parent.children.add(this);
    }
  }

  /** Register a cleanup. Returns a fn that detaches the cleanup before it
   *  runs (used by reactive nodes that dispose early). */
  add(fn: () => void): () => void {
    if (this.disposed) {
      try {
        fn();
      } catch {
        /* swallow — late cleanup */
      }
      return () => {};
    }
    this.cleanups.push(fn);
    return () => {
      const i = this.cleanups.lastIndexOf(fn);
      if (i >= 0) this.cleanups.splice(i, 1);
    };
  }

  addMountHook(fn: () => void): void {
    if (this.disposed) return;
    this.mountHooks.push(fn);
  }

  /** Fire mount hooks. Called once by `mount()` after the initial commit. */
  fireMount(): void {
    const hooks = this.mountHooks;
    this.mountHooks = [];
    for (const fn of hooks) {
      try {
        fn();
      } catch (err) {
        reportScopeError(err);
      }
    }
    if (this.children) for (const c of this.children) c.fireMount();
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    if (this.children) {
      for (const c of [...this.children]) c.dispose();
      this.children = null;
    }
    for (let i = this.cleanups.length - 1; i >= 0; i--) {
      try {
        this.cleanups[i]();
      } catch (err) {
        reportScopeError(err);
      }
    }
    this.cleanups.length = 0;
    if (this.parent !== null && this.parent.children !== null) {
      this.parent.children.delete(this);
    }
  }

  isDisposed(): boolean {
    return this.disposed;
  }
}

// -- the active scope stack ---------------------------------------------------

let active: Scope | null = null;

export function currentScope(): Scope | null {
  return active;
}

export function runWithScope<T>(scope: Scope, fn: () => T): T {
  const prev = active;
  active = scope;
  try {
    return fn();
  } finally {
    active = prev;
  }
}

/** Open a new child scope, run fn within it, return the scope (caller decides
 *  when to dispose). */
export function createScope(kind: ScopeKind, parent: Scope | null = active): Scope {
  return new Scope(kind, parent);
}

// -- scope-shaped helpers used by lifecycle/frame.ts and friends --------------

let pendingFrameScopes: Scope[] = [];

export function trackFrameScope(scope: Scope): void {
  pendingFrameScopes.push(scope);
}

/** Called by the renderer at end of frame to dispose all `frame`-kind scopes
 *  that opened during the frame. */
export function disposeFrameScopes(): void {
  const list = pendingFrameScopes;
  pendingFrameScopes = [];
  for (const s of list) s.dispose();
}

// -- error channel for cleanup-time exceptions --------------------------------

import { propagateErrorToBoundary } from "../components/error-channel";
function reportScopeError(err: unknown): void {
  // Cleanup-time errors don't have an obvious render-time boundary, but we
  // route them to the closest one anyway so the dev sees them.
  propagateErrorToBoundary(err);
}
