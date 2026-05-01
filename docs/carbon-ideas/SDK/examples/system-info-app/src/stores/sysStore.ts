/**
 * Tiny ring-buffer store for the CPU graph. Solid's `createStore`
 * would work too but is overkill — we only need a fixed-size array
 * that can be sampled from a draw block once per frame.
 */

import { createSignal } from "solid-js";

const CAPACITY = 64;
const [version, setVersion] = createSignal(0);
const buffer: number[] = [];

export const cpuSamples = {
  push(v: number) {
    buffer.push(v);
    if (buffer.length > CAPACITY) buffer.shift();
    setVersion((n) => n + 1);
  },
  /** Returns a copy snapshotted at the current frame. The draw block
   *  reads via this so it picks up changes when `version()` is
   *  observed by the surrounding component. */
  values(): number[] {
    void version();
    return buffer.slice();
  },
};
