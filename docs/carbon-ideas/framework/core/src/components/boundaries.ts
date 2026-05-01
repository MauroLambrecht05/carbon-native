// =============================================================================
// boundaries.ts — Suspense + ErrorBoundary.
//
// Both are normal components that:
//   1. Open an inner scope.
//   2. Tag the scope with a marker on `scope.meta` so the runtime can find them.
//   3. Render either children (success) or fallback (pending/error).
//
// Suspense holds children behind a fallback while any registered promise is
// pending. Children inside register promises by throwing a `SuspensePromise`
// during render or by calling the registry directly from a derive/effect.
//
// ErrorBoundary catches errors propagated through propagateErrorToBoundary —
// both render-time errors (caught synchronously here) and async ones (which
// reach us via the meta hook the error channel queries).
// =============================================================================

import { signal, effect } from "../reactivity/signal";
import { createScope, runWithScope, type Scope } from "../lifecycle/scope";
import type { Node } from "../types";
import { ViewNode } from "../renderer/scene-graph";

// -- Suspense ----------------------------------------------------------------

const SUSPENSE_TAG = Symbol.for("char.suspense");
type SuspenseTag = typeof SUSPENSE_TAG;

export interface SuspensePromise<T = unknown> extends Promise<T> {
  readonly __suspense: SuspenseTag;
}

export function suspensify<T>(p: Promise<T>): SuspensePromise<T> {
  Object.defineProperty(p, "__suspense", { value: SUSPENSE_TAG });
  return p as SuspensePromise<T>;
}

export function isSuspensePromise(v: unknown): v is SuspensePromise {
  return !!v && typeof v === "object" && (v as { __suspense?: unknown }).__suspense === SUSPENSE_TAG;
}

interface SuspenseRegistry {
  register(p: Promise<unknown>): void;
}

/** Look up the nearest Suspense registry on the scope chain. Returns null if
 *  no boundary; in that case the caller is expected to throw. */
export function findSuspenseRegistry(scope: Scope | null): SuspenseRegistry | null {
  let s = scope;
  while (s !== null) {
    const reg = s.meta?.get("__suspense") as SuspenseRegistry | undefined;
    if (reg) return reg;
    s = s.parent;
  }
  return null;
}

export function Suspense(props: {
  fallback: Node | (() => Node);
  children: Node | (() => Node);
}): Node {
  const host = ViewNode.create();
  host.setStyle("__slot", true);

  const pending = signal(0);
  const innerScope = createScope("component");
  innerScope.meta = innerScope.meta ?? new Map();
  innerScope.meta.set("__suspense", {
    register: (p: Promise<unknown>) => {
      pending.update((n) => n + 1);
      const settle = () => pending.update((n) => n - 1);
      p.then(settle, settle);
    },
  });

  let childrenNode: Node | null = null;
  let fallbackScope: Scope | null = null;
  let fallbackNode: Node | null = null;

  // Initial render — catch SuspensePromise thrown synchronously.
  try {
    childrenNode = runWithScope(innerScope, () =>
      typeof props.children === "function" ? (props.children as () => Node)() : props.children,
    );
  } catch (err) {
    if (isSuspensePromise(err)) {
      pending.update((n) => n + 1);
      const settle = () => pending.update((n) => n - 1);
      err.then(settle, settle);
    } else {
      throw err;
    }
  }

  effect(() => {
    const isPending = pending() > 0 || childrenNode === null;
    if (isPending) {
      if (fallbackNode === null) {
        if (childrenNode) {
          try { host.removeChild(childrenNode); } catch { /* not yet attached */ }
        }
        const s = createScope("component");
        fallbackScope = s;
        fallbackNode = runWithScope(s, () =>
          typeof props.fallback === "function" ? (props.fallback as () => Node)() : (props.fallback as Node),
        );
        host.appendChild(fallbackNode);
      }
      return;
    }
    if (fallbackNode !== null) {
      host.removeChild(fallbackNode);
      fallbackScope?.dispose();
      fallbackScope = null;
      fallbackNode = null;
    }
    if (childrenNode === null) {
      try {
        childrenNode = runWithScope(innerScope, () =>
          typeof props.children === "function" ? (props.children as () => Node)() : props.children,
        );
      } catch (err) {
        if (!isSuspensePromise(err)) throw err;
        return;
      }
    }
    try { host.appendChild(childrenNode); } catch { /* already attached */ }
  });

  return host;
}

// -- ErrorBoundary ------------------------------------------------------------

export function ErrorBoundary(props: {
  fallback: (err: unknown, reset: () => void) => Node;
  children: Node | (() => Node);
}): Node {
  const host = ViewNode.create();
  host.setStyle("__slot", true);

  const error = signal<unknown>(null);
  let innerScope = createScope("component");
  let childrenNode: Node | null = null;

  const setMeta = () => {
    innerScope.meta = innerScope.meta ?? new Map();
    innerScope.meta.set("__errorBoundary", (err: unknown) => error.set(err));
  };
  setMeta();

  const tryBuildChildren = () => {
    try {
      childrenNode = runWithScope(innerScope, () =>
        typeof props.children === "function" ? (props.children as () => Node)() : props.children,
      );
      host.appendChild(childrenNode);
    } catch (err) {
      error.set(err);
    }
  };
  tryBuildChildren();

  let fallbackScope: Scope | null = null;
  let fallbackNode: Node | null = null;

  effect(() => {
    const e = error();
    if (e !== null) {
      if (fallbackNode === null) {
        if (childrenNode) {
          try { host.removeChild(childrenNode); } catch { /* not attached */ }
        }
        const s = createScope("component");
        fallbackScope = s;
        const reset = () => {
          error.set(null);
          innerScope.dispose();
          innerScope = createScope("component");
          setMeta();
          childrenNode = null;
        };
        fallbackNode = runWithScope(s, () => props.fallback(e, reset));
        host.appendChild(fallbackNode);
      }
      return;
    }
    if (fallbackNode !== null) {
      host.removeChild(fallbackNode);
      fallbackScope?.dispose();
      fallbackScope = null;
      fallbackNode = null;
    }
    if (childrenNode === null) tryBuildChildren();
  });

  return host;
}
