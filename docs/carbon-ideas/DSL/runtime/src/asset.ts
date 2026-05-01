// Asset handle resolution. The DSL emits `__asset("<hash>")`; this
// helper looks the hash up in the bundle manifest and returns an
// `AssetHandle` the engine can render.
//
// The manifest is loaded once at startup via `@carbon/runtime`'s
// `bundleManifest()`. Hash → handle mapping is cached after the first
// lookup so repeat references are O(1).

import { resolveAsset, type AssetHandle } from "@carbon/runtime";

export type { AssetHandle };

const cache = new Map<string, AssetHandle>();

export function __asset(hash: string): AssetHandle {
  let h = cache.get(hash);
  if (h) return h;
  h = resolveAsset(hash);
  if (!h) {
    // The build guaranteed the hash exists; if we get here the bundle
    // is corrupt or the runtime/DSL versions disagree on hash format.
    throw new Error(
      `carbon-dsl: asset hash '${hash}' not found in bundle manifest. ` +
        `This usually means the bundle was rebuilt without the matching code, ` +
        `or the DSL and runtime versions are out of sync.`,
    );
  }
  cache.set(hash, h);
  return h;
}

/**
 * Test-only: clear the resolution cache so a hot-reload event in dev
 * mode replaces the underlying bytes without keeping a stale handle.
 * The runtime calls this when it receives an `asset-replaced` dev event.
 */
export function __invalidateAsset(hash: string): void {
  cache.delete(hash);
}
