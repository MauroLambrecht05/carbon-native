// Free-variable analysis for `worker fn`. See docs/07-worker-boundary.md
// §"Free-variable analysis".
//
// Given a FunctionDeclaration `fn`, walk its body looking for identifier
// references that resolve to bindings outside `fn`'s scope. For each
// such binding decide whether it's worker-safe.

import type { NodePath } from "@babel/core";
import * as t from "@babel/types";

export interface CapturedBinding {
  name: string;
  /** First reference path inside the worker body (for diagnostics). */
  refPath: NodePath<t.Identifier>;
  /** Where the binding is declared. */
  declAt: { filename: string | null; line: number; column: number };
  /** What kind of binding ("const-literal", "import", "let", ...). */
  kind: BindingKind;
}

export type BindingKind =
  | "param" | "local-const" | "local-let" | "local-var"
  | "const-literal" | "const-call-safe" | "const-arrow"
  | "let" | "var"
  | "import-safe" | "import-unsafe"
  | "function-decl"
  | "class-decl"
  | "unknown";

const SAFE_BUILTINS = new Set([
  "Math", "Number", "Object", "Array", "JSON", "Boolean", "String",
  "Symbol", "Error", "TypeError", "RangeError", "Promise", "Date",
  "ArrayBuffer", "Uint8Array", "Uint16Array", "Uint32Array",
  "Int8Array", "Int16Array", "Int32Array",
  "Float32Array", "Float64Array", "DataView",
  "console", "globalThis", "undefined", "NaN", "Infinity",
  "structuredClone",
]);

const SAFE_MODULE_PREFIXES = [
  "@carbon/dsl-runtime/worker",
  "@carbon/types/",
  "node:",
];

function isSafeModuleSource(src: string, allowList: ReadonlySet<string>): boolean {
  if (allowList.has(src)) return true;
  if (src.endsWith(".workers")) return true;
  if (src.endsWith(".workers.ts") || src.endsWith(".workers.js")) return true;
  for (const p of SAFE_MODULE_PREFIXES) if (src.startsWith(p)) return true;
  return false;
}

export function analyseWorkerCaptures(
  fn: NodePath<t.FunctionDeclaration>,
  workerSafeModules: ReadonlySet<string>,
): { captures: CapturedBinding[]; jsx: NodePath<t.Node>[] } {
  const captures: CapturedBinding[] = [];
  const jsx: NodePath<t.Node>[] = [];
  const fnScope = fn.scope;

  fn.traverse({
    JSXElement(p) { jsx.push(p); },
    JSXFragment(p) { jsx.push(p); },
    Identifier(p) {
      if (!p.isReferencedIdentifier()) return;
      const name = p.node.name;
      if (SAFE_BUILTINS.has(name)) return;

      const binding = p.scope.getBinding(name);
      if (!binding) return; // unresolved global; treat as benign

      // Local to the worker function?
      if (binding.scope === fnScope || isDescendantOf(binding.scope, fnScope)) return;

      // Determine whether the binding is worker-safe.
      const kind = classifyBinding(binding.path, workerSafeModules);
      if (isSafeKind(kind)) return;

      captures.push({
        name,
        refPath: p,
        declAt: locOf(binding.path),
        kind,
      });
    },
  });

  return { captures, jsx };
}

function isDescendantOf(scope: { parent: unknown }, ancestor: unknown): boolean {
  let s: { parent: unknown } | null = scope;
  while (s) {
    if (s === ancestor) return true;
    s = (s.parent as { parent: unknown }) ?? null;
  }
  return false;
}

function isSafeKind(k: BindingKind): boolean {
  return (
    k === "param" || k === "local-const" || k === "local-let" || k === "local-var" ||
    k === "const-literal" || k === "const-call-safe" ||
    k === "import-safe" || k === "function-decl"
  );
}

function classifyBinding(
  declPath: NodePath,
  safeMods: ReadonlySet<string>,
): BindingKind {
  if (declPath.isImportSpecifier() || declPath.isImportDefaultSpecifier() || declPath.isImportNamespaceSpecifier()) {
    const decl = declPath.parentPath;
    if (decl?.isImportDeclaration()) {
      return isSafeModuleSource(decl.node.source.value, safeMods) ? "import-safe" : "import-unsafe";
    }
    return "import-unsafe";
  }
  if (declPath.isFunctionDeclaration()) {
    // Allow other `worker fn` decls in the same module.
    const parent = declPath.parentPath;
    if (parent?.isLabeledStatement() && parent.node.label.type === "Identifier") {
      // After preprocessing, worker fn lives at `worker: { fn: function ... }`.
      // We accept any function-decl whose enclosing label is `worker`, `fn`,
      // or that itself is an ordinary module-level decl with a body that
      // doesn't itself capture UI state. The latter we can't easily check
      // here; we trust the user, treating function-decls as importable.
      return "function-decl";
    }
    return "function-decl";
  }
  if (declPath.isClassDeclaration()) return "class-decl";
  if (declPath.isVariableDeclarator()) {
    const decl = declPath.parentPath;
    if (!decl?.isVariableDeclaration()) return "unknown";
    const kind = decl.node.kind;
    const init = (declPath.node as t.VariableDeclarator).init;

    if (kind === "const") {
      if (init == null) return "local-const";
      if (isLiteralExpr(init)) return "const-literal";
      if (init.type === "CallExpression" && isCalleeSafe(init.callee)) return "const-call-safe";
      if (init.type === "ArrowFunctionExpression" || init.type === "FunctionExpression") return "const-arrow";
      // Fall through to "let-like" treatment.
    }
    return kind === "let" ? "let" : kind === "var" ? "var" : "unknown";
  }
  return "unknown";
}

function isLiteralExpr(n: t.Node): boolean {
  if (
    t.isStringLiteral(n) || t.isNumericLiteral(n) || t.isBigIntLiteral(n) ||
    t.isBooleanLiteral(n) || t.isNullLiteral(n) || t.isTemplateLiteral(n) ||
    t.isRegExpLiteral(n)
  ) return true;
  if (t.isUnaryExpression(n) && (n.operator === "-" || n.operator === "+") && isLiteralExpr(n.argument)) return true;
  if (t.isArrayExpression(n)) return n.elements.every((e) => e == null || (t.isExpression(e) && isLiteralExpr(e)));
  if (t.isObjectExpression(n)) {
    return n.properties.every((p) =>
      t.isObjectProperty(p) && (
        (t.isIdentifier(p.key) || t.isStringLiteral(p.key) || t.isNumericLiteral(p.key)) &&
        t.isExpression(p.value) && isLiteralExpr(p.value)
      )
    );
  }
  return false;
}

function isCalleeSafe(callee: t.Expression | t.V8IntrinsicIdentifier): boolean {
  if (t.isIdentifier(callee)) return SAFE_BUILTINS.has(callee.name);
  if (t.isMemberExpression(callee) && t.isIdentifier(callee.object)) {
    return SAFE_BUILTINS.has(callee.object.name);
  }
  return false;
}

function locOf(p: NodePath): { filename: string | null; line: number; column: number } {
  const loc = p.node.loc;
  const filename = (p.hub as unknown as { file?: { opts?: { filename?: string } } })?.file?.opts?.filename ?? null;
  return loc
    ? { filename, line: loc.start.line, column: loc.start.column }
    : { filename, line: 0, column: 0 };
}
