// `@needs("perm-a", "perm-b")` → strip + accumulate into ctx.permissions.

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { report } from "../validate";

export function needsDecorator(
  path: NodePath<t.Decorator>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  const expr = path.node.expression;
  if (!t.isCallExpression(expr)) return;
  const callee = expr.callee;
  if (!t.isIdentifier(callee) || callee.name !== "needs") return;

  const filename = state.filename ?? "<anon>";

  for (const arg of expr.arguments) {
    if (t.isSpreadElement(arg)) report(path, "NDS003", {});
    if (!t.isStringLiteral(arg)) report(path, "NDS003", {});
    const raw = (arg as t.StringLiteral).value;
    const loc = arg.loc?.start ?? { line: 0, column: 0 };
    const result = ctx.permissions.add(raw, {
      kind: "direct",
      file: filename,
      line: loc.line,
      column: loc.column,
    });
    if (result.startsWith("!")) {
      const detail = result.slice(1);
      // Try to discriminate "unknown category" from "grammar error" so
      // we surface NDS002 for the former and NDS001 for the latter.
      if (detail.startsWith("unknown permission category")) {
        const category = /'([^']+)'/.exec(detail)?.[1] ?? "?";
        report(path, "NDS002", { vars: { category } });
      } else {
        report(path, "NDS001", { vars: { detail } });
      }
    }
  }

  // Strip the decorator from its parent. Babel's API doesn't have a
  // single-decorator removal; we splice it out of the parent's
  // decorators array directly.
  path.remove();
}
