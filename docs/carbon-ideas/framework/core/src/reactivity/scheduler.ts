// =============================================================================
// scheduler.ts — frame-aligned scheduler with priority lanes.
//
// Phases per frame, in order:
//   1. WRITE_DRAIN          run input + normal lanes
//   2. LAYOUT_EFFECTS       layout-affecting effects
//   3. LAYOUT (engine)      requestLayout()
//   4. POST_LAYOUT_EFFECTS   useBox consumers, scroll-into-view
//   5. PAINT (engine)        requestPaint()
//   6. IDLE                  idle lane within budget
//
// Lanes: input | normal | layout | post-layout | idle.
//
// Starvation prevention: max re-runs per effect per drain (MAX_EFFECT_RERUNS).
// On exceed: log + drop the effect for this drain (it can re-arm next frame).
// =============================================================================

import {
  CLEAN,
  STALE,
  POSSIBLY_STALE,
  DISPOSED,
  type Computation,
  runComputation,
  _setFlushing,
} from "./internals";
import { getHost, hasHost } from "../runtime/host";

export type Lane = "input" | "normal" | "layout" | "post-layout" | "idle";

const LANES: Lane[] = ["input", "normal", "layout", "post-layout", "idle"];
const MAX_EFFECT_RERUNS = 64;

interface LaneQueue {
  pending: Set<Computation>;
}
function newLane(): LaneQueue {
  return { pending: new Set() };
}

export class SchedulerImpl {
  private lanes: Record<Lane, LaneQueue> = {
    input: newLane(),
    normal: newLane(),
    layout: newLane(),
    "post-layout": newLane(),
    idle: newLane(),
  };
  private rerunCounts = new WeakMap<Computation, number>();
  private hostUnsub: { unsubscribe(): void } | null = null;
  private running = false;
  private coalesced = new Map<string, () => void>();

  scheduleEffect(node: Computation, lane: Lane): void {
    if (node.state === DISPOSED) return;
    this.lanes[lane].pending.add(node);
    // Outside a frame-driven host (tests / pre-mount), wake up via microtask.
    if (!this.running && this.hostUnsub === null) {
      queueMicrotask(() => {
        if (this.hostUnsub === null) this.flushSync();
      });
    }
  }

  enqueueCoalesced(key: string, fn: () => void): void {
    this.coalesced.set(key, fn);
    if (!this.running && this.hostUnsub === null) {
      queueMicrotask(() => this.drainCoalesced());
    }
  }

  attachToHost(): void {
    if (this.hostUnsub !== null || !hasHost()) return;
    this.hostUnsub = getHost().onFrame((signal) => {
      if (signal === "tick") this.tick();
      else if (signal === "post-layout") this.runPostLayout();
    });
  }
  detachFromHost(): void {
    this.hostUnsub?.unsubscribe();
    this.hostUnsub = null;
  }

  tick(): void {
    if (this.running) return;
    this.running = true;
    _setFlushing(true);
    try {
      this.drainCoalesced();
      this.drainLane("input");
      this.drainLane("normal");
      this.drainLane("layout");
      if (hasHost()) getHost().requestLayout();
    } finally {
      _setFlushing(false);
      this.running = false;
      this.rerunCounts = new WeakMap();
    }
  }

  runPostLayout(): void {
    if (this.running) return;
    this.running = true;
    _setFlushing(true);
    try {
      this.drainLane("post-layout");
      if (hasHost()) getHost().requestPaint();
      this.drainLane("idle");
    } finally {
      _setFlushing(false);
      this.running = false;
    }
  }

  flushSync(): void {
    if (this.running) return;
    this.running = true;
    _setFlushing(true);
    try {
      this.drainCoalesced();
      for (const lane of LANES) this.drainLane(lane);
    } finally {
      _setFlushing(false);
      this.running = false;
    }
  }

  private drainLane(lane: Lane): void {
    const q = this.lanes[lane];
    while (q.pending.size > 0) {
      const batch = [...q.pending];
      q.pending.clear();
      for (const node of batch) {
        if (node.state === DISPOSED) continue;
        const count = (this.rerunCounts.get(node) ?? 0) + 1;
        this.rerunCounts.set(node, count);
        if (count > MAX_EFFECT_RERUNS) {
          if (hasHost())
            getHost().log?.(
              "error",
              `Char: effect re-ran ${count} times in one drain — likely a cycle. Dropping.`,
            );
          continue;
        }
        if (node.state === STALE || node.state === POSSIBLY_STALE) {
          runComputation(node);
        } else {
          node.state = CLEAN;
        }
      }
    }
  }

  private drainCoalesced(): void {
    if (this.coalesced.size === 0) return;
    const batch = [...this.coalesced.values()];
    this.coalesced.clear();
    for (const fn of batch) {
      try {
        fn();
      } catch (err) {
        if (hasHost()) getHost().log?.("error", `Char: coalesced task threw: ${String(err)}`);
      }
    }
  }
}

export const defaultScheduler = new SchedulerImpl();

// Public re-export under the documented name. Most consumers should use
// `defaultScheduler` rather than constructing their own.
export class Scheduler extends SchedulerImpl {}
