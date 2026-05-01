// Diagnostic helpers + suggestion engine. See docs/05-diagnostics.md.

import type { NodePath } from "@babel/core";

export type DiagCode =
  | "NFN001" | "NFN002" | "NFN003"
  | "NSG001" | "NSG002"
  | "DRW001" | "DRW002" | "DRW003" | "DRW004"
  | "ONB001" | "ONB002"
  | "WRK001" | "WRK002" | "WRK003" | "WRK004"
  | "NDS001" | "NDS002" | "NDS003"
  | "AST001" | "AST002" | "AST003"
  | "PRE001";

export interface DiagnosticContext {
  /** Optional candidate list for `did you mean` suggestion. */
  candidates?: Iterable<string>;
  /** Optional cross-file frame to attach. */
  related?: { filename: string; loc: { line: number; column: number }; gutter?: string };
  /** Token to show in the message body alongside the suggestion. */
  needle?: string;
  /** Free-form template variables. */
  vars?: Record<string, string | number>;
}

const TEMPLATES: Record<DiagCode, string> = {
  NFN001: "unknown plugin '{plugin}'{declared}",
  NFN002: "plugin '{plugin}' has no command '{cmd}'{suggestion}",
  NFN003: "expected 'plugin.command' on the right-hand side of `native fn`, got `{source}`",

  NSG001: "plugin '{plugin}' has no event '{evt}'{suggestion}",
  NSG002: "could not infer initial value for `native signal` of type `{tsType}` — declare manually with nativeSignal()",

  DRW001: "JSX is not allowed inside a `draw` block",
  DRW002: "`await` is not allowed inside a `draw` block — paint passes must complete in one frame",
  DRW003: "reading reactive signal `{name}` inside a `draw` block — pass it as a prop instead",
  DRW004: "unknown draw op `{name}` — known: {known}",

  ONB001: "unknown plugin '{plugin}' in `on` block{declared}",
  ONB002: "plugin '{plugin}' does not declare event '{evt}'{suggestion}",

  WRK001: "`worker fn` body captures UI-thread binding `{name}` declared at {declAt} — workers run on the engine thread",
  WRK002: "JSX is not allowed inside a `worker fn` body",
  WRK003: "`worker fn` returning a function value is not transferable across the engine boundary",
  WRK004: "two `worker fn`s named `{name}` declared in the same module",

  NDS001: "{detail}",
  NDS002: "unknown permission category '{category}' — known: fs, net, shell, clipboard, notifications, plugin",
  NDS003: "@needs() arguments must be string literals",

  AST001: "asset file not found: `{path}`",
  AST002: "asset path `{path}` is outside the project root",
  AST003: "asset `{path}` has unsupported MIME type{detail}",

  PRE001: "ambiguous label rewrite near `{snippet}` — file an issue if this is intentional source",
};

export function suggest(input: string, candidates: Iterable<string>): string | null {
  const list = [...candidates];
  if (list.length === 0) return null;

  let best: { name: string; dist: number } | null = null;
  const max = Math.max(2, Math.floor(input.length / 4));
  for (const cand of list) {
    const d = levenshtein(input, cand);
    if (d <= max && (!best || d < best.dist)) best = { name: cand, dist: d };
  }
  if (best) return best.name;

  // Substring fallback: pick the candidate whose lowercase contains the
  // input's lowercase (useful for long prefix-shared names).
  const needle = input.toLowerCase();
  const sub = list.find((c) => c.toLowerCase().includes(needle));
  return sub ?? null;
}

function levenshtein(a: string, b: string): number {
  if (a === b) return 0;
  if (!a.length) return b.length;
  if (!b.length) return a.length;
  // Two-row DP, O(min(a,b)) space.
  const [s, t] = a.length < b.length ? [a, b] : [b, a];
  const prev = new Array(s.length + 1);
  for (let i = 0; i <= s.length; i++) prev[i] = i;
  let curr = new Array(s.length + 1);
  for (let j = 1; j <= t.length; j++) {
    curr[0] = j;
    for (let i = 1; i <= s.length; i++) {
      const cost = s[i - 1] === t[j - 1] ? 0 : 1;
      curr[i] = Math.min(curr[i - 1] + 1, prev[i] + 1, prev[i - 1] + cost);
    }
    [curr, prev] = [prev, curr];
  }
  return prev[s.length];
}

export class MultiFrameError extends Error {
  constructor(message: string, readonly frames: Array<{ filename: string; loc: { line: number; column: number }; gutter?: string }> = []) {
    super(message);
    this.name = "MultiFrameError";
  }
}

export function report(
  path: NodePath,
  code: DiagCode,
  ctx: DiagnosticContext = {},
): never {
  let template = TEMPLATES[code];
  let suggestion = "";
  if (ctx.needle && ctx.candidates) {
    const guess = suggest(ctx.needle, ctx.candidates);
    if (guess) suggestion = ` (did you mean '${guess}'?)`;
  }

  const allVars: Record<string, string> = {
    ...(ctx.vars ?? {}) as Record<string, string>,
    suggestion,
  };
  const message = template.replace(/\{(\w+)\}/g, (_, k) => allVars[k] ?? "");

  // Build code-frame at this path; Babel attaches loc info.
  const err = path.buildCodeFrameError(`carbon-dsl[${code}]: ${message}`, MultiFrameError);
  if (ctx.related && err instanceof MultiFrameError) err.frames.push(ctx.related);
  throw err;
}

/**
 * Soft variant: the caller wants to surface a non-fatal warning. Babel
 * has no first-class warn channel, so we route through a callback the
 * BuildContext owns. For now we just `console.warn` with a stable
 * prefix; the CLI's diagnostic printer recognises it.
 */
export function warn(filename: string, code: DiagCode, message: string): void {
  // eslint-disable-next-line no-console
  console.warn(`carbon-dsl[${code}] ${filename}: ${message}`);
}

export function declaredList(known: Iterable<string>): string {
  const arr = [...known];
  return arr.length === 0 ? " — no plugins declared" : ` — declared plugins: ${arr.sort().join(", ")}`;
}
