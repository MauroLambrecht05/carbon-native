// =============================================================================
// host.ts — the seam between Char and the engine.
//
// Char never calls FFI directly. It calls into a small `Host` interface
// implemented by `@carbon/runtime` in production and by an in-memory mock in
// tests. This buys three things:
//
//   1. The framework can be unit-tested without spinning up the engine.
//   2. The exact shape of every FFI call is documented in one place.
//   3. Future engine-version drift is contained: replace the host adapter,
//      not every call site.
//
// The `Host` is a singleton resolved lazily so consumers (e.g. test harnesses,
// hot-reload supervisors) can install a different implementation before
// `mount()` runs.
// =============================================================================

import type { NodeHandle, Box, StyleValue, DrawOp, AssetHandle } from "./protocol";

/** A live subscription to a host event channel. */
export interface HostSubscription {
  /** Stop receiving events. Idempotent. */
  unsubscribe(): void;
}

/** The "ready" signals the framework consumes to drive its phases. */
export type FrameSignal = "tick" | "post-layout" | "post-paint";

export interface Host {
  // ---------------------------------------------------------------------------
  // Scene graph mutation. All node ids are opaque; the framework never inspects
  // them. Hosts may use bigints, integers, or pointers — the wire choice does
  // not leak.
  // ---------------------------------------------------------------------------
  createNode(kind: NodeKind): NodeHandle;
  destroyNode(handle: NodeHandle): void;
  appendChild(parent: NodeHandle, child: NodeHandle): void;
  insertBefore(parent: NodeHandle, child: NodeHandle, before: NodeHandle): void;
  removeChild(parent: NodeHandle, child: NodeHandle): void;

  // ---------------------------------------------------------------------------
  // Per-kind setters. The framework never sends "every property" — it sends
  // individual key updates so the engine can mark precise dirtiness.
  // ---------------------------------------------------------------------------
  setStyle(handle: NodeHandle, key: string, value: StyleValue): void;
  setText(handle: NodeHandle, content: string): void;
  setImageSrc(handle: NodeHandle, asset: AssetHandle): void;
  setDrawOps(handle: NodeHandle, ops: ReadonlyArray<DrawOp>): void;

  // ---------------------------------------------------------------------------
  // Layout queries. Read after the engine has signalled `post-layout` for the
  // current frame; otherwise the value is stale.
  // ---------------------------------------------------------------------------
  measure(handle: NodeHandle): Box;

  // ---------------------------------------------------------------------------
  // Frame driver. The host is the source of truth for time. The framework
  // subscribes to vsync and drives all of its phases off the resulting events.
  // ---------------------------------------------------------------------------
  onFrame(cb: (signal: FrameSignal, timestampMs: number) => void): HostSubscription;

  /**
   * Request that the engine perform a layout pass on dirty subtrees. Returns
   * the timestamp (host-clock ms) at which the host promises to fire a
   * `post-layout` frame signal. The framework treats the call as
   * fire-and-forget; correctness depends on the host honouring the contract.
   */
  requestLayout(): void;
  requestPaint(): void;

  // ---------------------------------------------------------------------------
  // Plugin/event channel. Channels are namespaced as `<plugin>::<event>`.
  // ---------------------------------------------------------------------------
  listen<T>(channel: string, cb: (payload: T) => void): HostSubscription;

  /** IPC: invoke a typed native command. Returns a promise that settles on the
   *  next host-clock tick (microtask) once the engine answers. */
  invoke<T>(command: string, payload: unknown): Promise<T>;

  // ---------------------------------------------------------------------------
  // Visibility. The host pings whenever a node enters or leaves the viewport,
  // is occluded, or moves to/from a hidden tab.
  // ---------------------------------------------------------------------------
  onVisibility(handle: NodeHandle, cb: (visible: boolean) => void): HostSubscription;

  // ---------------------------------------------------------------------------
  // Devtools / diagnostics. May be a no-op host.
  // ---------------------------------------------------------------------------
  reportMetric?(name: string, value: number): void;
  log?(level: "trace" | "debug" | "info" | "warn" | "error", msg: string): void;

  // ---------------------------------------------------------------------------
  // Hot reload hooks. The host calls these when a fresh bundle arrives.
  // Implementing them is optional; if absent, hot reload performs a full
  // remount instead of state preservation.
  // ---------------------------------------------------------------------------
  onHotReloadAccept?(cb: (snapshot: unknown) => void): HostSubscription;
  saveHotReloadSnapshot?(snapshot: unknown): void;
}

export type NodeKind = "View" | "Text" | "Image" | "Draw" | "Portal" | "Sheet";

// -----------------------------------------------------------------------------
// Resolution. The framework resolves the host once at `mount()` time. We keep
// a thin indirection so a test can install a host before mount.
// -----------------------------------------------------------------------------

let installed: Host | null = null;

export function installHost(host: Host): void {
  installed = host;
}

export function getHost(): Host {
  if (!installed) {
    throw new Error(
      "Char: no host installed. Call installHost() before mount(), or import " +
        "from '@carbon/runtime' which installs the production host as a side effect."
    );
  }
  return installed;
}

/** True if a host is installed. Used by debug utilities; production code
 *  should call getHost() and rely on its throw. */
export function hasHost(): boolean {
  return installed !== null;
}
