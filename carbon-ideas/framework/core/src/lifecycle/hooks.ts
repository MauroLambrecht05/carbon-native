// =============================================================================
// hooks.ts — public lifecycle hooks.
//
// All hooks attach to whatever scope is currently active. Calling them outside
// a scope is a programming error and we throw — better a loud failure at
// component-construction time than a silent leak.
// =============================================================================

import { currentScope, createScope, runWithScope, trackFrameScope, type Scope } from "./scope";
import { effect } from "../reactivity/signal";
import type { Box } from "../runtime/protocol";
import { getHost } from "../runtime/host";

function requireScope(name: string): Scope {
  const s = currentScope();
  if (s === null) {
    throw new Error(`Char: ${name}() called outside a component or scope.`);
  }
  return s;
}

/** Run after the first commit. Component-scoped. */
export function onMount(fn: () => void): void {
  requireScope("onMount").addMountHook(fn);
}

/** Run when the enclosing scope disposes. */
export function onCleanup(fn: () => void): void {
  requireScope("onCleanup").add(fn);
}

/** Run on every visible frame. Paused while the host reports the component
 *  hidden. The first frame after re-show fires with dt = (frameTime). */
export function onFrame(fn: (dt: number) => void): void {
  const scope = requireScope("onFrame");
  let last = -1;
  let visible = true;
  const sub = getHost().onFrame((sig, t) => {
    if (sig !== "tick") return;
    if (!visible) {
      last = -1;
      return;
    }
    const dt = last < 0 ? 16 : t - last;
    last = t;
    try {
      fn(dt);
    } catch (err) {
      reportFromHook(err);
    }
  });
  scope.add(() => sub.unsubscribe());
  // Visibility tracking is best-effort: the scope may not be associated with
  // a particular node yet. The Show/For implementations call setVisible on
  // their scope's meta to drive this.
  scope.meta = scope.meta ?? new Map();
  scope.meta.set("__onFrameSetVisible", (v: boolean) => {
    visible = v;
  });
}

/** Run after each layout pass that touched this component's primary node. */
export function onLayout(fn: (box: Box) => void): void {
  const scope = requireScope("onLayout");
  // Layout effects re-run in the post-layout scheduler lane. We schedule a
  // simple effect at lane "post-layout"; the renderer hooks the box source.
  const eff = effect(() => {
    const box = (scope.meta?.get("__primaryBox") as () => Box | undefined)?.();
    if (box) fn(box);
  }, { lane: "post-layout" });
  scope.add(() => eff.dispose());
}

/** Run when the host visibility for this component changes. */
export function onVisibilityChange(fn: (visible: boolean) => void): void {
  const scope = requireScope("onVisibilityChange");
  scope.meta = scope.meta ?? new Map();
  // The renderer attaches an actual host subscription to the primary node and
  // calls into here. We register the user fn in the meta map so the renderer
  // can find it.
  const arr = (scope.meta.get("__visibilityCbs") as Array<(v: boolean) => void> | undefined) ?? [];
  arr.push(fn);
  scope.meta.set("__visibilityCbs", arr);
  scope.add(() => {
    const i = arr.indexOf(fn);
    if (i >= 0) arr.splice(i, 1);
  });
}

// -- scope constructors -------------------------------------------------------

export function frameScope<T>(fn: () => T): T {
  const s = createScope("frame");
  trackFrameScope(s);
  return runWithScope(s, fn);
}

export function passScope<T>(fn: () => T): T {
  const s = createScope("pass");
  try {
    return runWithScope(s, fn);
  } finally {
    s.dispose();
  }
}

export function gestureScope<T>(fn: () => T): T {
  // The caller is responsible for disposing — gesture scopes outlive the
  // construction call (the gesture is in flight). We expose the scope via
  // the returned value's meta so callers can dispose it on gesture end.
  const s = createScope("gesture");
  return runWithScope(s, () => {
    const result = fn();
    // Tag the result so the dispatcher can find the scope.
    (result as unknown as { __scope?: Scope }).__scope = s;
    return result;
  });
}

// -- error channel re-import for hook callbacks -------------------------------
import { propagateErrorToBoundary } from "../components/error-channel";
function reportFromHook(err: unknown): void {
  propagateErrorToBoundary(err);
}
