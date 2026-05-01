// Reserved-vs-user identifier resolution for `draw` blocks. See
// docs/08-draw-blocks.md §"reserved vs user identifier rule".

import type { NodePath } from "@babel/core";
import type * as t from "@babel/types";

export const DRAW_OPS = new Set([
  "rect", "circle", "oval", "line", "arc", "path",
  "text", "image", "clip", "unclip", "transform", "push", "pop",
]);

/**
 * Decide whether a CallExpression's callee inside a `draw` body should
 * be rewritten to `$.<name>(...)`. Returns one of:
 *   - "op"    : it's a primitive op, rewrite as $.name(...)
 *   - "subdraw": it's a user-declared draw block, rewrite as $.subdraw(name, ...)
 *   - "passthrough": it's an ordinary user call; leave alone.
 */
export function classifyDrawCallee(
  callee: NodePath<t.Expression | t.V8IntrinsicIdentifier>,
): "op" | "subdraw" | "passthrough" {
  if (!callee.isIdentifier()) return "passthrough";
  const name = callee.node.name;

  // Resolve in scope; an enclosing binding shadows the reserved name.
  const binding = callee.scope.getBinding(name);
  if (binding) {
    if (isDrawBlockBinding(binding.path)) return "subdraw";
    // Any other resolved binding wins over the reserved set.
    return "passthrough";
  }

  if (DRAW_OPS.has(name)) return "op";
  return "passthrough";
}

/** True if the binding's path is a draw-block decl (a `draw:` labelled fn). */
export function isDrawBlockBinding(p: NodePath): boolean {
  // After preprocessing, `draw F(...)` becomes `draw: function F(...) { ... }`.
  // The binding's declaration path is the FunctionDeclaration; its
  // parent is the LabeledStatement whose label.name === "draw".
  if (!p.isFunctionDeclaration()) return false;
  const parent = p.parentPath;
  if (!parent || !parent.isLabeledStatement()) return false;
  const lbl = parent.node.label;
  return lbl.type === "Identifier" && lbl.name === "draw";
}

/**
 * The set of identifier names known to be Solid / Char signal
 * accessors *as a callee*. Used by the `draw` visitor to flag
 * DRW003. We can't be perfectly precise without full type info, but
 * the heuristic catches the common case: the binding's
 * VariableDeclarator's init is `createSignal(...)` whose result is
 * destructured `[accessor, setter]`, and the user is calling
 * `accessor()`.
 */
export function isReactiveAccessorCall(
  callee: NodePath<t.Expression | t.V8IntrinsicIdentifier>,
): boolean {
  if (!callee.isIdentifier()) return false;
  const binding = callee.scope.getBinding(callee.node.name);
  if (!binding) return false;
  const decl = binding.path;
  // `const [foo, setFoo] = createSignal(...)` — binding path on `foo`
  // is an ArrayPattern element. Walk up to the VariableDeclarator.
  const variableDeclarator = decl.findParent((p) => p.isVariableDeclarator());
  if (!variableDeclarator) return false;
  const init = (variableDeclarator.node as t.VariableDeclarator).init;
  if (!init || init.type !== "CallExpression") return false;
  const c = init.callee;
  if (c.type !== "Identifier") return false;
  // Solid: createSignal; Char: signal. Either form is a tuple-shape
  // accessor when the LHS is an ArrayPattern.
  if (c.name !== "createSignal" && c.name !== "signal") return false;
  const id = (variableDeclarator.node as t.VariableDeclarator).id;
  return id.type === "ArrayPattern";
}
