// =============================================================================
// @carbon/char — public API.
//
// What user code imports from. The DSL's lowered output also targets this
// surface, so the export shape is part of the framework/DSL contract; do not
// rename or remove without bumping the DSL compatibility version (see
// docs/12-versioning.md).
// =============================================================================

// --- reactivity ---
export { signal, derive, effect, batch, untrack, flushSync, asAccessor } from "./reactivity/signal";
export type { SignalOptions, DeriveOptions, EffectOptions, ComputationRef } from "./reactivity/signal";
export { nativeSignal } from "./reactivity/native-signal";
export type { NativeSignalOpts } from "./reactivity/native-signal";
export { Scheduler, defaultScheduler } from "./reactivity/scheduler";
export type { Lane } from "./reactivity/scheduler";

// --- rendering ---
export { mount, unmount } from "./renderer/mount";
export type { MountOptions, MountHandle } from "./renderer/mount";
export {
  ViewNode,
  TextNode,
  ImageNode,
  DrawNode,
  PortalNode,
  SheetNode,
} from "./renderer/scene-graph";

// --- components ---
export { Suspense, ErrorBoundary, suspensify, isSuspensePromise } from "./components/boundaries";
export { Show, For, Index, Switch, Match } from "./components/control-flow";
export { createContext, useContext } from "./components/context";
export type { Context } from "./components/context";
export { setRootErrorHandler } from "./components/error-channel";

// --- lifecycle ---
export {
  onMount,
  onCleanup,
  onFrame,
  onLayout,
  onVisibilityChange,
  frameScope,
  passScope,
  gestureScope,
  createScope,
  currentScope,
  Scope,
} from "./lifecycle";
export type { ScopeKind } from "./lifecycle";

// --- layout ---
export { useBox } from "./layout/use-box";
export type { BoxAccessor, Box } from "./layout/use-box";

// --- store (opt-in) ---
export { createStore } from "./store";
export type { SetStoreFunction } from "./store";

// --- runtime (host installation: applications normally don't touch this;
//     `@carbon/runtime` calls installHost() as a side-effect of its import) ---
export { installHost, getHost, hasHost } from "./runtime/host";
export type { Host, HostSubscription, NodeKind, FrameSignal } from "./runtime/host";
export type { NodeHandle, AssetHandle, Box as ProtocolBox, StyleValue, DrawOp, PaintOp } from "./runtime/protocol";
export { MockHost } from "./runtime/mock-host";

// --- types ---
export type { Node, Component, Signal, Derived, Effect } from "./types";
