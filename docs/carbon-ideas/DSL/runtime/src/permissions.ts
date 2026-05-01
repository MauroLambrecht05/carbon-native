// Runtime permission shims.
//
// The host gates every IPC call against the bundle's permission set,
// so user code never needs to assert at runtime. These helpers exist
// for:
//
//   - test runners that simulate denied permissions;
//   - devtools panels that surface "this call needs <perm>" hints;
//   - third-party libraries that want to check a capability before
//     attempting an operation that would otherwise throw.

import { listGrantedPermissions } from "@carbon/runtime";

let cached: ReadonlySet<string> | null = null;

function granted(): ReadonlySet<string> {
  if (cached) return cached;
  cached = new Set(listGrantedPermissions());
  return cached;
}

/**
 * Throws if `perm` is not in the granted set. Returns silently otherwise.
 */
export function assertPermission(perm: string): void {
  const set = granted();
  if (set.has(perm)) return;
  // Match wildcard patterns the user may have granted (`fs:read:*`).
  for (const grant of set) {
    if (matches(grant, perm)) return;
  }
  throw new PermissionError(perm);
}

export class PermissionError extends Error {
  constructor(readonly required: string) {
    super(`carbon: permission '${required}' not granted by the host`);
    this.name = "PermissionError";
  }
}

function matches(grant: string, requested: string): boolean {
  if (grant === requested) return true;
  if (!grant.includes("*")) return false;
  const pattern = "^" + grant.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$";
  return new RegExp(pattern).test(requested);
}

/** Test-only: drop the cached permissions so a test can simulate
 *  re-loading with a different grant set. */
export function __resetPermissionsCache(): void {
  cached = null;
}
