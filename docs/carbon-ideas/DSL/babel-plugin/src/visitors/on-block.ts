// `on plugin.evt (param) { body }`
//
// After preprocessing this is parsed as:
//   on: __on__plugin__evt((param) => { body });
//
// Lowered to:
//   onCleanup(listen("plugin::evt", (param) => { body }));
//
// If the labelled statement appears at module top level, no
// `onCleanup` wrapper is emitted (top-level subscriptions live for the
// life of the module — the runtime cleans up at shutdown).

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { importHelper } from "../imports";
import { report, declaredList } from "../validate";
import { decodePluginName } from "../preprocessor";
import { replacePreservingLoc } from "../source-map";

const SYNTH = /^__on__(.+?)__(.+)$/;

export function onBlock(
  path: NodePath<t.LabeledStatement>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  if (path.node.label.name !== "on") return;
  const exprStmt = path.get("body");
  if (!exprStmt.isExpressionStatement()) return;
  const call = exprStmt.get("expression");
  if (!call.isCallExpression()) return;
  const callee = call.node.callee;
  if (!t.isIdentifier(callee)) return;
  const m = SYNTH.exec(callee.name);
  if (!m) return;

  const plugin = decodePluginName(m[1]);
  const evt = m[2];

  // Validate against manifest.
  if (!ctx.plugins.has(plugin)) {
    report(path, "ONB001", { vars: { plugin, declared: declaredList(ctx.plugins.keys()) } });
  }
  const found = ctx.resolveEvent(plugin, evt);
  if (!found) {
    report(path, "ONB002", {
      vars: { plugin, evt, suggestion: "" },
      candidates: ctx.plugins.get(plugin)!.events.keys(),
      needle: evt,
    });
  }

  const filename = state.filename ?? "<anon>";
  ctx.importPluginPermissions(plugin, filename);
  ctx.recordNativeRef(filename, plugin, `evt:${evt}`);

  // The argument the synthesised call holds is the user's arrow.
  if (call.node.arguments.length !== 1) {
    report(path, "ONB002", { vars: { plugin, evt, suggestion: "" } });
  }
  const handler = call.node.arguments[0];
  if (!t.isArrowFunctionExpression(handler) && !t.isFunctionExpression(handler)) {
    report(path, "ONB002", { vars: { plugin, evt, suggestion: "" } });
  }

  const program = path.findParent((p) => p.isProgram()) as NodePath<t.Program>;
  const listenId = importHelper(program, state, ctx, "listen");

  const channel = t.stringLiteral(`${plugin}::${evt}`);
  const listenCall = t.callExpression(listenId, [channel, handler as t.Expression]);

  // Decide whether to wrap in onCleanup. We wrap when the on-block sits
  // inside a function (component) scope; we do not wrap at module top
  // level.
  const insideFn = path.findParent((p) => p.isFunctionParent());
  const enclosingProgram = path.findParent((p) => p.isProgram());
  const isTopLevel = insideFn?.node === enclosingProgram?.node;

  if (isTopLevel) {
    replacePreservingLoc(path, t.expressionStatement(listenCall));
    return;
  }

  const onCleanupId = importHelper(program, state, ctx, "onCleanup");
  const wrapper = t.expressionStatement(
    t.callExpression(onCleanupId, [listenCall]),
  );
  replacePreservingLoc(path, wrapper);
}
