// =============================================================================
// error-channel.ts — routing errors to the nearest ErrorBoundary.
//
// The reactive kernel must never `throw` out of a notification — it would
// corrupt the graph. Anything that catches synchronously (effects, derives,
// scheduler tasks, native-signal handlers) calls propagateErrorToBoundary().
//
// Resolution algorithm:
//   1. Walk the active scope chain upward.
//   2. For each scope, check `meta.__errorBoundary`. If set, call it.
//   3. If we run out of scopes, call the global handler — by default, log via
//      the host. The app entry can override via `setRootErrorHandler`.
// =============================================================================

import { currentScope, type Scope } from "../lifecycle/scope";
import { hasHost, getHost } from "../runtime/host";

export type ErrorHandler = (err: unknown) => void;

let rootHandler: ErrorHandler = (err) => {
  if (hasHost()) getHost().log?.("error", `Char unhandled: ${describeError(err)}`);
  // Re-throw asynchronously so test runners and devtools observe it but the
  // current call stack continues to unwind.
  queueMicrotask(() => {
    throw err;
  });
};

export function setRootErrorHandler(h: ErrorHandler): void {
  rootHandler = h;
}

export function propagateErrorToBoundary(err: unknown): void {
  let s: Scope | null = currentScope();
  while (s !== null) {
    const handler = s.meta?.get("__errorBoundary") as ErrorHandler | undefined;
    if (handler) {
      try {
        handler(err);
      } catch (innerErr) {
        // A boundary that itself throws bubbles up.
        err = innerErr;
        s = s.parent;
        continue;
      }
      return;
    }
    s = s.parent;
  }
  rootHandler(err);
}

function describeError(err: unknown): string {
  if (err instanceof Error) return `${err.name}: ${err.message}\n${err.stack ?? ""}`;
  try {
    return JSON.stringify(err);
  } catch {
    return String(err);
  }
}
