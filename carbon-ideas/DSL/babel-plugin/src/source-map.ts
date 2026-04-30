// Source-map helpers. Babel preserves loc data when you replace nodes
// only if you copy it manually; these helpers do the copying.

import * as t from "@babel/types";

export function copyLoc<T extends t.Node>(src: t.Node, dst: T): T {
  if (src.loc) dst.loc = src.loc;
  // start/end are non-typed but used by some sourcemap consumers.
  const sa = src as unknown as { start?: number; end?: number };
  const da = dst as unknown as { start?: number; end?: number };
  if (sa.start != null) da.start = sa.start;
  if (sa.end != null) da.end = sa.end;
  return dst;
}

/**
 * Replace `path.node` with `repl`, copying location info and
 * comments. Wraps `path.replaceWith` to centralise the boilerplate.
 */
export function replacePreservingLoc(
  path: { node: t.Node; replaceWith(n: t.Node): unknown },
  repl: t.Node,
): void {
  copyLoc(path.node, repl);
  t.inheritsComments(repl, path.node);
  path.replaceWith(repl);
}

/**
 * Wrap a sequence of statements in a way that's loc-bearing — important
 * for `replaceWithMultiple`. Each new statement gets the source location
 * of the original so an error in the lowered code points at the right
 * place in the original source.
 */
export function locStatements(src: t.Node, stmts: t.Statement[]): t.Statement[] {
  return stmts.map((s) => copyLoc(src, s));
}
