// Devtools tracing wrappers.
//
// The host's devtools panel reads spans posted via `devtoolsTrace`.
// `withSpan(label, fn)` wraps a (sync or async) function so its
// duration shows up in the timing panel. `trace(name, payload)` is a
// fire-and-forget instantaneous event.
//
// In production builds (`process.env.CARBON_DEVTOOLS !== "1"`) the
// helpers degrade to a direct call with no overhead, so leaving them
// in lowered code is free.

import { devtoolsTrace, devtoolsSpan } from "@carbon/runtime";

const ENABLED = typeof process !== "undefined" && process.env?.CARBON_DEVTOOLS === "1";

export function trace(name: string, payload?: Record<string, unknown>): void {
  if (!ENABLED) return;
  devtoolsTrace(name, payload ?? {});
}

export function withSpan<T>(label: string, fn: () => T): T {
  if (!ENABLED) return fn();
  const end = devtoolsSpan(label);
  try {
    const r = fn();
    if (r instanceof Promise) {
      return r.finally(() => end()) as unknown as T;
    }
    end();
    return r;
  } catch (err) {
    end(err instanceof Error ? err : new Error(String(err)));
    throw err;
  }
}
