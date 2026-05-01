// =============================================================================
// use-box.ts — observe measured layout for a node.
//
// `useBox()` returns a callable accessor whose value tracks the measured
// `{ x, y, w, h }` after each layout pass. Reading inside a derive/effect
// subscribes; the underlying signal updates in the post-layout phase.
// =============================================================================

import { signal, effect } from "../reactivity/signal";
import { onCleanup } from "../lifecycle/hooks";
import { getHost } from "../runtime/host";
import type { Box } from "../runtime/protocol";
import type { Node } from "../types";

export interface BoxAccessor {
  (): Box;
  /** Pass to a node's `ref` prop to attach. */
  bind(node: Node): void;
}

export type { Box };

const ZERO: Box = { x: 0, y: 0, w: 0, h: 0 };

const boxEq = (a: Box, b: Box) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;

export function useBox(): BoxAccessor {
  const sig = signal<Box>(ZERO, { equals: boxEq });
  let dispose: (() => void) | null = null;

  const accessor = (() => sig()) as BoxAccessor;
  accessor.bind = (node: Node) => {
    dispose?.();
    // Effect at the post-layout lane: re-runs whenever the scheduler drains
    // post-layout, reads from the host, and writes the signal. Downstream
    // consumers re-run only when the box actually changes (signal equality).
    const eff = effect(() => {
      sig.set(getHost().measure(node.handle));
    }, { lane: "post-layout" });
    dispose = () => eff.dispose();
    onCleanup(() => {
      dispose?.();
      dispose = null;
    });
  };
  return accessor;
}
