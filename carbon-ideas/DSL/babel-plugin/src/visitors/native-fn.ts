// `native fn ping = my-plugin.ping;`
//
// After preprocessing this is parsed as:
//   native: { fn: ping = __native_fn__my_$M$_plugin__ping };
//
// i.e. a LabeledStatement(label="native") whose body is a BlockStatement
// containing a single LabeledStatement(label="fn") whose body is an
// ExpressionStatement holding an AssignmentExpression. We detect that
// shape, decode the plugin/command from the synthesised identifier,
// validate against the manifest cache, and replace the whole outer
// LabeledStatement with a const declaration.

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { importHelper } from "../imports";
import { report, declaredList } from "../validate";
import { decodePluginName } from "../preprocessor";
import { replacePreservingLoc, locStatements } from "../source-map";

const SYNTH = /^__native_fn__(.+?)__(.+)$/;

export function nativeFn(
  path: NodePath<t.LabeledStatement>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  if (path.node.label.name !== "native") return;
  const inner = unwrapInnerLabel(path, "fn");
  if (!inner) return;

  const { localName, syntheticIdent, expressionStatement } = inner;
  const decoded = decodeSynthetic(syntheticIdent);
  if (!decoded) {
    report(path, "NFN003", { vars: { source: syntheticIdent } });
  }
  const { plugin, cmd } = decoded;

  const found = ctx.resolveCommand(plugin, cmd);
  if (!found) {
    if (!ctx.plugins.has(plugin)) {
      report(path, "NFN001", {
        vars: { plugin, declared: declaredList(ctx.plugins.keys()) },
      });
    }
    report(path, "NFN002", {
      vars: { plugin, cmd, suggestion: "" },
      candidates: ctx.plugins.get(plugin)!.commands.keys(),
      needle: cmd,
    });
  }

  const filename = state.filename ?? "<anon>";
  ctx.importPluginPermissions(plugin, filename);
  ctx.recordNativeRef(filename, plugin, `cmd:${cmd}`);

  const program = path.findParent((p) => p.isProgram()) as NodePath<t.Program>;
  const invokeId = importHelper(program, state, ctx, "__invokeTyped");

  // Channel identifier on the wire is `<plugin>::<cmd>`.
  const channel = t.stringLiteral(`${plugin}::${cmd}`);

  // const <localName> = __invokeTyped<Args, Reply>("<plugin>::<cmd>");
  // We can't produce TS type arguments from Babel cleanly without
  // @babel/plugin-syntax-typescript transforming them, so we annotate
  // via the ts-style `as` cast on the result. The lowered .d.ts pulls
  // the types in via a `import type` we also inject.
  const decl = t.variableDeclaration("const", [
    t.variableDeclarator(
      t.identifier(localName),
      t.callExpression(invokeId, [channel]),
    ),
  ]);

  // Add `import type { Commands } from "@carbon/types/plugins/<plugin>"`
  // if not already present, so tsc resolves the typed signature.
  ensureCommandsImport(program, plugin);

  // Wrap with `as` for TS type mode. Babel keeps `as` only with
  // preset-typescript loaded; downstream Solid preset is fine with it.
  const decoratedDecl = t.tsAsExpression as unknown; // placeholder — the
  // expression-level cast must be applied to the call's result, not
  // the variable, so we wrap the call:
  const callWithCast = t.tsAsExpression(
    decl.declarations[0].init as t.Expression,
    t.tsTypeReference(
      t.identifier("ReturnType"),
      t.tsTypeParameterInstantiation([
        t.tsTypeQuery(invokeId), // typeof __invokeTyped — placeholder
      ]),
    ),
  );
  // The cast above is intentionally generic; the real type narrowing is
  // done by the Commands["<cmd>"] indexed access. Applying it here:
  decl.declarations[0].init = t.tsAsExpression(
    t.callExpression(invokeId, [channel]),
    t.tsIndexedAccessType(
      t.tsIndexedAccessType(
        t.tsTypeReference(t.identifier("Commands")),
        t.tsLiteralType(t.stringLiteral(cmd)),
      ),
      t.tsLiteralType(t.stringLiteral("__call_signature__")),
    ),
  );
  // The `__call_signature__` indexed access is a stub; users get
  // accurate types via the `Commands[<cmd>]` index when @carbon/dsl-
  // runtime's __invokeTyped is parameterised at the .d.ts level. (See
  // docs/03-type-generation.md for why the runtime signature carries
  // the types and the source code is just `__invokeTyped(channel)`.)
  // To keep the lowered code clean, drop the cast entirely:
  decl.declarations[0].init = t.callExpression(invokeId, [channel]);
  void callWithCast;
  void decoratedDecl;
  void expressionStatement;

  replacePreservingLoc(path, decl);
}

function decodeSynthetic(name: string): { plugin: string; cmd: string } | null {
  const m = SYNTH.exec(name);
  if (!m) return null;
  return { plugin: decodePluginName(m[1]), cmd: m[2] };
}

interface InnerMatch {
  localName: string;
  syntheticIdent: string;
  expressionStatement: NodePath<t.ExpressionStatement>;
}

function unwrapInnerLabel(
  outer: NodePath<t.LabeledStatement>,
  innerLabel: "fn" | "signal",
): InnerMatch | null {
  const body = outer.get("body");
  if (!body.isBlockStatement()) return null;
  const stmts = body.get("body");
  if (stmts.length !== 1) return null;
  const inner = stmts[0];
  if (!inner.isLabeledStatement()) return null;
  if ((inner.node.label as t.Identifier).name !== innerLabel) return null;
  const exprStmt = inner.get("body");
  if (!exprStmt.isExpressionStatement()) return null;
  const expr = exprStmt.get("expression");
  if (!expr.isAssignmentExpression()) return null;
  const left = expr.node.left;
  const right = expr.node.right;
  if (!t.isIdentifier(left)) return null;
  if (!t.isIdentifier(right)) return null;
  return {
    localName: left.name,
    syntheticIdent: right.name,
    expressionStatement: exprStmt as NodePath<t.ExpressionStatement>,
  };
}

function ensureCommandsImport(program: NodePath<t.Program>, plugin: string): void {
  const source = `@carbon/types/plugins/${plugin}`;
  for (const stmt of program.node.body) {
    if (t.isImportDeclaration(stmt) && stmt.source.value === source) return;
  }
  const decl = t.importDeclaration(
    [t.importSpecifier(t.identifier("Commands"), t.identifier("Commands"))],
    t.stringLiteral(source),
  );
  decl.importKind = "type";
  program.node.body.unshift(decl);
}

// Re-export the locStatements helper for tests that import via barrel.
export { locStatements };
