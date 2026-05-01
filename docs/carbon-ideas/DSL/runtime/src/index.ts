// Runtime entry — re-exports the helpers the Babel plugin emits calls
// to. User code should not import from here directly.

export { __invokeTyped } from "./invoke";
export {
  __drawList,
  type DrawBuilder,
  type PaintOpts,
  type TextOpts,
  type ImageOpts,
  type PathBuilder,
  type DrawList,
} from "./draw";
export { __asset, type AssetHandle } from "./asset";
export { __workerProxy, registerWorker } from "./worker";
export { listen, nativeSignal } from "./events";
export { assertPermission } from "./permissions";
export { trace, withSpan } from "./devtools";

// ABI marker. `@carbon/dsl-babel` checks this at startup to refuse
// running against an incompatible runtime.
export const __DSL_ABI__ = 1;
