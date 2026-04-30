// =============================================================================
// native-signal.ts — bridge from a host event channel to a Char signal.
//
// The DSL lowers `native signal x = plugin::evt` to nativeSignal().
//
// Coalescing strategies:
//   "latest"   keep only the last value seen between frames (default)
//   "all"      apply every value in order
//   "throttle" keep latest, forward at most once per N frames
//
// Errors emitted by the channel propagate to the nearest ErrorBoundary
// instead of becoming signal values.
// =============================================================================

import { signal, type SignalOptions } from "./signal";
import { defaultScheduler } from "./scheduler";
import { getHost } from "../runtime/host";
import { onCleanup } from "../lifecycle/hooks";
import { propagateErrorToBoundary } from "../components/error-channel";
import type { Signal } from "../types";

export interface NativeSignalOpts<T> extends SignalOptions<T> {
  coalesce?: "latest" | "all" | { kind: "throttle"; everyFrames: number };
  transform?: (raw: unknown) => T;
}

export function nativeSignal<T>(
  channel: string,
  initial: T,
  opts: NativeSignalOpts<T> = {},
): Signal<T> {
  const sig = signal<T>(initial, opts);
  const transform = opts.transform ?? ((x: unknown) => x as T);
  const coalesce = opts.coalesce ?? "latest";

  let frameCounter = 0;
  let pending: { value: T } | null = null;

  const onValue = (raw: unknown) => {
    if (raw instanceof Error) {
      propagateErrorToBoundary(raw);
      return;
    }
    let v: T;
    try {
      v = transform(raw);
    } catch (err) {
      propagateErrorToBoundary(err);
      return;
    }
    if (coalesce === "all") {
      sig.set(v);
      return;
    }
    if (coalesce === "latest") {
      defaultScheduler.enqueueCoalesced(`native:${channel}`, () => sig.set(v));
      return;
    }
    pending = { value: v };
    defaultScheduler.enqueueCoalesced(`native:${channel}`, () => {
      if (pending === null) return;
      frameCounter = (frameCounter + 1) % coalesce.everyFrames;
      if (frameCounter !== 0) return;
      sig.set(pending.value);
      pending = null;
    });
  };

  const sub = getHost().listen(channel, onValue);
  onCleanup(() => sub.unsubscribe());
  return sig;
}
