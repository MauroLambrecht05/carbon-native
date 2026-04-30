// `native signal cpu = sysinfo::cpu_usage;`  (or `sysinfo.cpu_usage`)
//
// After preprocessing:
//   native: { signal: cpu = __native_sig__sysinfo__cpu_usage };
//
// Lowered to:
//   const cpu = nativeSignal<Events["cpu_usage"]>("sysinfo::cpu_usage", 0);
//
// Initial value is derived from the payload type string we read from
// the generated .d.ts (manifest.ts loaded that for us).

import type { NodePath, PluginPass } from "@babel/core";
import * as t from "@babel/types";

import type { BuildContext } from "../context";
import { importHelper } from "../imports";
import { report, declaredList } from "../validate";
import { decodePluginName } from "../preprocessor";
import { replacePreservingLoc } from "../source-map";

const SYNTH = /^__native_sig__(.+?)__(.+)$/;

export function nativeSignal(
  path: NodePath<t.LabeledStatement>,
  ctx: BuildContext,
  state: PluginPass,
): void {
  if (path.node.label.name !== "native") return;
  const inner = unwrap(path);
  if (!inner) return;
  const decoded = decode(inner.syntheticIdent);
  if (!decoded) return; // not the signal shape; native-fn visitor handled it
  const { plugin, evt } = decoded;

  const found = ctx.resolveEvent(plugin, evt);
  if (!found) {
    if (!ctx.plugins.has(plugin)) {
      report(path, "NFN001", { vars: { plugin, declared: declaredList(ctx.plugins.keys()) } });
    }
    report(path, "NSG001", {
      vars: { plugin, evt, suggestion: "" },
      candidates: ctx.plugins.get(plugin)!.events.keys(),
      needle: evt,
    });
  }
  const { event } = found;

  const filename = state.filename ?? "<anon>";
  ctx.importPluginPermissions(plugin, filename);
  ctx.recordNativeRef(filename, plugin, `evt:${evt}`);

  const program = path.findParent((p) => p.isProgram()) as NodePath<t.Program>;
  const nativeSignalId = importHelper(program, state, ctx, "nativeSignal");

  const initial = event.initial != null
    ? parseLiteralOrFallback(event.initial, event.payloadType)
    : initialFromTsType(event.payloadType);

  const channel = t.stringLiteral(`${plugin}::${evt}`);

  const call = t.callExpression(nativeSignalId, [channel, initial]);
  const decl = t.variableDeclaration("const", [
    t.variableDeclarator(t.identifier(inner.localName), call),
  ]);

  replacePreservingLoc(path, decl);
}

function unwrap(outer: NodePath<t.LabeledStatement>): { localName: string; syntheticIdent: string } | null {
  const body = outer.get("body");
  if (!body.isBlockStatement()) return null;
  const stmts = body.get("body");
  if (stmts.length !== 1) return null;
  const inner = stmts[0];
  if (!inner.isLabeledStatement()) return null;
  if ((inner.node.label as t.Identifier).name !== "signal") return null;
  const e = inner.get("body");
  if (!e.isExpressionStatement()) return null;
  const ax = e.get("expression");
  if (!ax.isAssignmentExpression()) return null;
  const left = ax.node.left;
  const right = ax.node.right;
  if (!t.isIdentifier(left) || !t.isIdentifier(right)) return null;
  return { localName: left.name, syntheticIdent: right.name };
}

function decode(name: string): { plugin: string; evt: string } | null {
  const m = SYNTH.exec(name);
  if (!m) return null;
  return { plugin: decodePluginName(m[1]), evt: m[2] };
}

/**
 * Map a TS type string to a literal initial. The payload-type string
 * comes from manifest.ts's small d.ts lexer.
 */
function initialFromTsType(ts: string): t.Expression {
  const trimmed = ts.trim();

  // Optional null union: `T | null` keeps the user-visible accessor type
  // identical but lets us pick `null` as the safe initial.
  if (/\|\s*null\b/.test(trimmed) || /\bnull\s*\|/.test(trimmed)) return t.nullLiteral();

  if (trimmed === "number") return t.numericLiteral(0);
  if (trimmed === "string") return t.stringLiteral("");
  if (trimmed === "boolean") return t.booleanLiteral(false);
  if (trimmed === "bigint") return t.bigIntLiteral("0");
  if (/^\w+\[\]$/.test(trimmed) || /^Array<.+>$/.test(trimmed)) return t.arrayExpression([]);

  // Records, interfaces, anything else: null. The DSL widens the type.
  return t.nullLiteral();
}

/**
 * Parse a literal-source string (`"42"`, `"'hi'"`, etc.) supplied via
 * `[events.<n>] initial = ...` in plugin.toml. Falls back to the
 * type-derived default if parsing fails.
 */
function parseLiteralOrFallback(literal: string, ts: string): t.Expression {
  try {
    const parsed = JSON.parse(literal);
    if (typeof parsed === "number") return t.numericLiteral(parsed);
    if (typeof parsed === "string") return t.stringLiteral(parsed);
    if (typeof parsed === "boolean") return t.booleanLiteral(parsed);
    if (parsed === null) return t.nullLiteral();
  } catch {
    // fall through
  }
  return initialFromTsType(ts);
}
