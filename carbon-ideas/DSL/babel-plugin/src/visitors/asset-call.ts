// `asset("./logo.png")` → `__asset("<hash>")` and record into the asset
// graph for bundle emission.

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { importHelper } from "../imports";
import { report } from "../validate";
import { replacePreservingLoc } from "../source-map";

export function assetCall(
  path: NodePath<t.CallExpression>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  const callee = path.node.callee;
  if (!t.isIdentifier(callee) || callee.name !== "asset") return;

  // Skip if the user has bound their own `asset` in scope.
  const binding = path.scope.getBinding("asset");
  if (binding) return;

  const args = path.node.arguments;
  if (args.length !== 1 || !t.isStringLiteral(args[0])) {
    report(path, "AST001", { vars: { path: "<non-literal>" } });
  }

  const filename = state.filename ?? "<anon>";
  const relPath = (args[0] as t.StringLiteral).value;

  const result = ctx.assets.resolve(relPath, filename);
  switch (result.kind) {
    case "missing":
      report(path, "AST001", { vars: { path: relPath } });
    // eslint-disable-next-line no-fallthrough
    case "outside-project":
      report(path, "AST002", { vars: { path: relPath } });
    // eslint-disable-next-line no-fallthrough
    case "unsupported-mime":
      report(path, "AST003", {
        vars: {
          path: relPath,
          detail: result.sniffed ? `: ${result.sniffed}` : ": no recognised magic bytes",
        },
      });
    // eslint-disable-next-line no-fallthrough
    case "ok": {
      const program = path.findParent((p) => p.isProgram()) as NodePath<t.Program>;
      const id = importHelper(program, state, ctx, "__asset");
      const replacement = t.callExpression(id, [t.stringLiteral(result.entry.hash)]);
      replacePreservingLoc(path, replacement);
      return;
    }
  }
}
