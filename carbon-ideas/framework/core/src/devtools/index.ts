// =============================================================================
// devtools/index.ts — devtools introspection.
//
// We expose a tiny inspector surface that the Carbon devtools UI consumes via
// the host's metric/log channels. Production builds tree-shake everything
// here away (the entry is a no-op when `__CHAR_DEV__` is false).
// =============================================================================

import { hasHost, getHost } from "../runtime/host";

declare const __CHAR_DEV__: boolean | undefined;

const DEV = typeof __CHAR_DEV__ !== "undefined" ? __CHAR_DEV__ : true;

export function reportFrameMetric(name: string, value: number): void {
  if (!DEV || !hasHost()) return;
  getHost().reportMetric?.(name, value);
}

export function devLog(level: "trace" | "debug" | "info" | "warn" | "error", msg: string): void {
  if (!DEV || !hasHost()) return;
  getHost().log?.(level, msg);
}

/** Snapshot the current scope tree for the inspector. Returns a plain object
 *  so it can be serialised across the FFI boundary. */
export interface ScopeSnapshot {
  id: number;
  kind: string;
  childCount: number;
  contextKeys: string[];
  children: ScopeSnapshot[];
}

import { type Scope } from "../lifecycle/scope";

export function snapshotScope(scope: Scope): ScopeSnapshot {
  return {
    id: scope.id,
    kind: scope.kind,
    childCount: scope.children?.size ?? 0,
    contextKeys: scope.context ? [...scope.context.keys()].map((s) => s.description ?? "?") : [],
    children: scope.children ? [...scope.children].map(snapshotScope) : [],
  };
}
