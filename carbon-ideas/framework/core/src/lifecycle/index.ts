// Re-export the lifecycle public surface. The internal split (scope.ts vs
// hooks.ts) keeps the dependency direction clean: scope.ts has no
// dependency on the reactive layer, hooks.ts pulls them together.

export {
  onMount,
  onCleanup,
  onFrame,
  onLayout,
  onVisibilityChange,
  frameScope,
  passScope,
  gestureScope,
} from "./hooks";

export { Scope, createScope, currentScope, runWithScope } from "./scope";
export type { ScopeKind } from "./scope";
