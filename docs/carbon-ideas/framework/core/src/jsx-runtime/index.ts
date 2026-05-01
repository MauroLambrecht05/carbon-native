// =============================================================================
// jsx-runtime/index.ts — the entry point that `jsxImportSource: "@carbon/char"`
// resolves to.
//
// TypeScript compiles `<View style={...}>{children}</View>` to:
//
//   import { jsx } from "@carbon/char/jsx-runtime";
//   jsx(View, { style: ..., children: ... })
//
// (or `jsxs` if there are multiple children). Our `View`, `Text`, etc. are
// string-typed in JSX; we discriminate by the type argument:
//
//   - if `type` is a string ("View", "Text", ...): construct an element
//   - if `type` is a function: it's a user component — call it and return
//     the resulting Node. We open a fresh component scope first.
//
// `Fragment` is a Symbol; the JSX runtime returns the children array as-is.
// =============================================================================

import { createElement, type ElementName } from "../renderer/elements";
import { createScope, runWithScope, currentScope } from "../lifecycle/scope";
import type { Node } from "../types";

export const Fragment = Symbol.for("char.Fragment");
export type Fragment = typeof Fragment;

type Type = ElementName | ((props: Record<string, unknown>) => Node) | typeof Fragment;

export function jsx(type: Type, props: Record<string, unknown> | null, key?: unknown): Node | Node[] {
  void key; // we don't use keys at the JSX boundary; <For> handles list keys
  return createNode(type, props ?? {});
}
export const jsxs = jsx;
export const jsxDEV = jsx;

function createNode(type: Type, props: Record<string, unknown>): Node | Node[] {
  if (type === Fragment) {
    const children = props.children;
    return Array.isArray(children) ? (children as Node[]) : ([children as Node]);
  }
  if (typeof type === "string") {
    return createElement(type as ElementName, props);
  }
  // User component: open a child scope so component-local effects, refs, and
  // cleanups attach there.
  const parent = currentScope();
  const scope = createScope("component", parent);
  const result = runWithScope(scope, () => type(props));
  // We want `scope.dispose` to also destroy the produced node. Tag the node
  // so the parent renderer knows about the scope, and have the scope dispose
  // the node when it tears down.
  if (result && typeof result === "object" && "handle" in (result as object)) {
    scope.add(() => {
      try {
        (result as Node).destroy();
      } catch {
        /* node may already be destroyed by parent */
      }
    });
    (result as Node & { __scope?: typeof scope }).__scope = scope;
  }
  return result;
}

// -- typing -------------------------------------------------------------------
// Re-export the JSX namespace from a sibling so consumers compile under
// `jsxImportSource: "@carbon/char"`.
export type * from "./jsx";
