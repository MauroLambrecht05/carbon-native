// =============================================================================
// mount.ts — the `mount(App, opts)` entry point.
//
// Steps:
//   1. Open the app scope.
//   2. Run the App component once inside the scope. The body builds the
//      scene-graph subtree using the JSX runtime.
//   3. Attach the produced Node to the engine's root surface.
//   4. Attach the scheduler to the host frame driver (vsync).
//   5. Fire mount hooks (onMount).
//
// `unmount(handle)` reverses all of the above.
// =============================================================================

import type { Component, Node } from "../types";
import { createScope } from "../lifecycle/scope";
import { runWithScope } from "../lifecycle/scope";
import { defaultScheduler } from "../reactivity/scheduler";
import { getHost } from "../runtime/host";
import { ViewNode } from "./scene-graph";

export interface MountOptions {
  /** Surface name to attach to. The host knows how to resolve it. Common
   *  values: "root", "overlay", "tooltip". */
  root?: string;
}

export interface MountHandle {
  unmount(): void;
  /** The root scope. Tests inspect this to assert structure. */
  readonly scope: ReturnType<typeof createScope>;
  /** The root node produced by App(). */
  readonly node: Node;
}

export function mount<P>(component: Component<P>, opts: MountOptions = {}): MountHandle {
  const scope = createScope("app", null);
  const host = getHost();

  // Resolve the root surface. The host does the actual work; we just hand
  // it a fresh "View" handle so the engine can re-parent.
  const rootSurface = ViewNode.create();
  void opts.root; // surface is selected via host internals; opts.root is metadata

  const result = runWithScope(scope, () => component({} as P));
  // `result` may be a Node or an array. Single root only — wrap if needed.
  const rootChild = Array.isArray(result) ? wrapList(result as Node[]) : (result as Node);
  rootSurface.appendChild(rootChild);

  defaultScheduler.attachToHost();

  // Mount hooks fire after the first commit. We assume the first paint
  // happens on the next host frame; we register a one-shot.
  const sub = host.onFrame((sig) => {
    if (sig === "post-paint") {
      sub.unsubscribe();
      scope.fireMount();
    }
  });

  return {
    scope,
    node: rootChild,
    unmount() {
      sub.unsubscribe();
      defaultScheduler.detachFromHost();
      scope.dispose();
      try {
        rootSurface.removeChild(rootChild);
      } catch {
        /* already detached */
      }
      rootSurface.destroy();
    },
  };
}

export function unmount(handle: MountHandle): void {
  handle.unmount();
}

function wrapList(nodes: Node[]): ViewNode {
  const v = ViewNode.create();
  for (const n of nodes) v.appendChild(n);
  return v;
}

export type { Node };
