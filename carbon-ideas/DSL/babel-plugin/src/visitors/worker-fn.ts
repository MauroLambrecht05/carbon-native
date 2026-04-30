// `worker fn name(args) { body }`
//
// After preprocessing:
//   worker: { fn: function name(args) { body } }
//
// Lowering emits a UI-side proxy at the original site and pushes a
// `WorkerSpec` into `BuildContext.workers`. The CLI reads
// `dist/.workers.json` and emits the side-files later.

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { importHelper } from "../imports";
import { report } from "../validate";
import { analyseWorkerCaptures } from "../scope-analysis";
import { replacePreservingLoc } from "../source-map";

export function workerFn(
  path: NodePath<t.LabeledStatement>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  if (path.node.label.name !== "worker") return;
  const inner = unwrap(path);
  if (!inner) return;
  const { fnPath } = inner;

  // 1. Reject JSX in body (WRK002) and scan captures (WRK001).
  const { captures, jsx } = analyseWorkerCaptures(fnPath, ctx.workerSafeModules);
  if (jsx.length > 0) report(jsx[0], "WRK002", {});
  if (captures.length > 0) {
    const c = captures[0];
    report(c.refPath, "WRK001", {
      vars: {
        name: c.name,
        declAt: `${c.declAt.filename ?? "<anon>"}:${c.declAt.line}:${c.declAt.column}`,
      },
    });
  }

  // 2. Reject return type that's a function (WRK003).
  if (fnPath.node.returnType && isFunctionTypeAnnotation(fnPath.node.returnType)) {
    report(fnPath, "WRK003", {});
  }

  // 3. Compute the worker id.
  const filename = state.filename ?? "<anon>";
  const fnName = fnPath.node.id?.name ?? path.scope.generateUid("worker");
  const moduleId = filename
    .replace(/\\/g, "/")
    .replace(/\.[tj]sx?$/, "")
    .replace(/^.*?(?=src\/|app\/|examples\/|$)/, ""); // shorten to project-relative-ish
  const id = `${moduleId || fnName}#${fnName}`;

  // 4. Detect duplicate names within this module (WRK004).
  const existing = ctx.workers.groupBySourceFile().get(filename) ?? [];
  for (const w of existing) {
    if (w.id === id) report(fnPath, "WRK004", { vars: { name: fnName } });
  }

  // 5. Push spec.
  ctx.workers.add({
    id,
    sourceFile: filename,
    declaration: t.cloneNode(fnPath.node, /* deep */ true),
    requiredImports: [], // populated by the CLI's emitter step from the cloned body
    isAsync: !!fnPath.node.async,
  });

  // 6. Replace the labelled-statement with the UI-side proxy.
  const program = path.findParent((p) => p.isProgram()) as NodePath<t.Program>;
  const proxyId = importHelper(program, state, ctx, "__workerProxy");

  const decl = t.variableDeclaration("const", [
    t.variableDeclarator(
      t.identifier(fnName),
      t.callExpression(proxyId, [t.stringLiteral(id)]),
    ),
  ]);

  replacePreservingLoc(path, decl);
}

interface InnerWorker {
  fnPath: NodePath<t.FunctionDeclaration>;
}

function unwrap(outer: NodePath<t.LabeledStatement>): InnerWorker | null {
  const body = outer.get("body");
  if (!body.isBlockStatement()) return null;
  const stmts = body.get("body");
  if (stmts.length !== 1) return null;
  const inner = stmts[0];
  if (!inner.isLabeledStatement()) return null;
  if ((inner.node.label as t.Identifier).name !== "fn") return null;
  const fn = inner.get("body");
  if (!fn.isFunctionDeclaration()) return null;
  return { fnPath: fn as NodePath<t.FunctionDeclaration> };
}

function isFunctionTypeAnnotation(ann: t.TSTypeAnnotation | t.TypeAnnotation | t.Noop): boolean {
  if (ann.type !== "TSTypeAnnotation") return false;
  const ta = ann.typeAnnotation;
  return ta.type === "TSFunctionType";
}
