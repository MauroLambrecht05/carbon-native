// `draw F(props) { ... }` (after preprocessing: `draw: function F(...)`)
// → `function F(props) { return __drawList(($) => { rewritten body }); }`.
//
// The rewritten body has every reserved op call (rect, circle, ...)
// turned into `$.rect(...)`, and every call to a sibling draw block
// turned into `$.subdraw(<Sibling>, ...)`. JSX, await, and reads of
// reactive accessors are rejected with diagnostics.

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { importHelper } from "../imports";
import { report } from "../validate";
import { DRAW_OPS, classifyDrawCallee, isReactiveAccessorCall } from "../identifiers";
import { replacePreservingLoc } from "../source-map";

export function drawBlock(
  path: NodePath<t.LabeledStatement>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  if (path.node.label.name !== "draw") return;
  const fnDecl = path.get("body");
  if (!fnDecl.isFunctionDeclaration()) return;

  // Reject async/generator draws.
  if (fnDecl.node.async || fnDecl.node.generator) {
    report(path, "DRW002", {});
  }

  // Walk the body, collecting ops and validating along the way.
  const builderId = path.scope.generateUidIdentifier("$");
  const body = fnDecl.get("body");

  body.traverse({
    JSXElement(p) { report(p, "DRW001", {}); },
    JSXFragment(p) { report(p, "DRW001", {}); },
    AwaitExpression(p) { report(p, "DRW002", {}); },
    CallExpression(p) {
      const callee = p.get("callee");

      if (isReactiveAccessorCall(callee)) {
        const name = (callee.node as t.Identifier).name;
        report(p, "DRW003", { vars: { name } });
      }

      const klass = classifyDrawCallee(callee);
      if (klass === "op") {
        // Rewrite `rect(...)` → `$.rect(...)`
        const name = (callee.node as t.Identifier).name;
        p.node.callee = t.memberExpression(t.cloneNode(builderId), t.identifier(name));
      } else if (klass === "subdraw") {
        // `MyOther(args)` → `$.subdraw(MyOther, ...args)`
        const name = (callee.node as t.Identifier).name;
        const newArgs: t.Expression[] = [t.identifier(name), ...p.node.arguments.filter((a) => t.isExpression(a)) as t.Expression[]];
        p.node.callee = t.memberExpression(t.cloneNode(builderId), t.identifier("subdraw"));
        p.node.arguments = newArgs;
      } else {
        // passthrough — but flag DRW004 for an unresolved identifier
        // that *looks* like a typo of an op name.
        if (callee.isIdentifier() && !p.scope.getBinding(callee.node.name)) {
          const close = nearestOp(callee.node.name);
          if (close) {
            report(p, "DRW004", {
              vars: { name: callee.node.name, known: [...DRAW_OPS].sort().join(", ") },
            });
          }
        }
      }
    },
  });

  // Build the wrapping arrow: ($) => { <body> }
  const arrow = t.arrowFunctionExpression([builderId], body.node);

  const program = path.findParent((p) => p.isProgram()) as NodePath<t.Program>;
  const drawListId = importHelper(program, state, ctx, "__drawList");

  const newBody = t.blockStatement([
    t.returnStatement(t.callExpression(drawListId, [arrow])),
  ]);

  // Build the replacement function declaration.
  const replacement = t.functionDeclaration(
    fnDecl.node.id ?? t.identifier(path.scope.generateUid("Draw")),
    fnDecl.node.params,
    newBody,
    false, // generator
    false, // async
  );
  // Carry TS return-type annotation if present (we strip it; the body
  // returns DrawList which the runtime types).
  if (fnDecl.node.returnType) replacement.returnType = fnDecl.node.returnType;

  replacePreservingLoc(path, replacement);
  void ctx;
  void state;
}

function nearestOp(name: string): string | null {
  // simple heuristic: any op whose first 2 chars match
  const prefix = name.slice(0, 2);
  for (const op of DRAW_OPS) if (op.startsWith(prefix)) return op;
  return null;
}
