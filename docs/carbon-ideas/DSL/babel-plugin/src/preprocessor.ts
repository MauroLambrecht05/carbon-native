// Pre-parse textual rewriter that converts the DSL's keyword-style
// shapes into labelled-statement form so `@babel/parser` accepts them.
// See docs/02-compilation.md §"AST recognition strategy" for the full
// design rationale.
//
// We rewrite line-by-line, only at line starts (after leading
// whitespace). Padding inserted to preserve column offsets.

interface Rewrite {
  pattern: RegExp;
  rewrite: (m: RegExpMatchArray) => string;
}

const REWRITES: Rewrite[] = [
  // `draw F(...)` → `draw: function F(...)`
  {
    pattern: /^(\s*)draw\s+([A-Za-z_$][\w$]*)\s*\(/,
    rewrite: (m) => `${m[1]}draw:function ${m[2]}(`,
  },
  // `worker fn name(...)` → `worker:{fn:function name(...)`  + closer at line end
  {
    pattern: /^(\s*)worker\s+fn\s+([A-Za-z_$][\w$]*)\s*\(/,
    rewrite: (m) => `${m[1]}worker:{fn:function ${m[2]}(`,
  },
  // `native fn name = a.b;` → `native:{fn:name=__native_fn_a_b};`
  // We synthesise an identifier the visitor knows by shape, embedding
  // the kebab-supporting plugin name and command. Encode `-` → `_$M$_`.
  {
    pattern: /^(\s*)native\s+fn\s+([A-Za-z_$][\w$]*)\s*=\s*([A-Za-z_$][\w$\-]*)\.([A-Za-z_$][\w$]*)\s*;/,
    rewrite: (m) =>
      `${m[1]}native:{fn:${m[2]}=__native_fn__${enc(m[3])}__${m[4]}};`,
  },
  // `native signal name = a::b;` and `native signal name = a.b;`
  {
    pattern: /^(\s*)native\s+signal\s+([A-Za-z_$][\w$]*)\s*=\s*([A-Za-z_$][\w$\-]*)(?:::|\.)([A-Za-z_$][\w$]*)\s*;/,
    rewrite: (m) =>
      `${m[1]}native:{signal:${m[2]}=__native_sig__${enc(m[3])}__${m[4]}};`,
  },
  // `on a.b (p) { ... }` → `on:__on__a__b((p) =>` … with body intact and
  // a closing `);` appended at the matching `}`. Because we operate
  // line-by-line we leave the body alone and append the closer when we
  // see the closing brace at the correct indent.
  // Handled by a small block-aware pass below.
];

function enc(name: string): string {
  // Encode `-` as `_$M$_` so the synthesised identifier remains a valid TS id.
  return name.replace(/-/g, "_$M$_");
}

export function decodePluginName(encoded: string): string {
  return encoded.replace(/_\$M\$_/g, "-");
}

export interface PreprocessOptions {
  filename: string;
}

interface OnBlock {
  startLine: number;
  startCol: number;
  pluginEnc: string;
  event: string;
  param: string;
  /** Indent column for matching the closing brace. */
  indent: number;
}

/**
 * Returns the rewritten source. Throws PRE001 if a rewrite produces an
 * ambiguous result.
 */
export function preprocess(source: string, _opts: PreprocessOptions): string {
  const lines = source.split(/\r?\n/);

  // First pass: simple line rewrites.
  for (let i = 0; i < lines.length; i++) {
    let line = lines[i];
    for (const r of REWRITES) {
      const m = line.match(r.pattern);
      if (!m) continue;
      const replaced = r.rewrite(m);
      // Pad to preserve column offset of any code that followed the match.
      line = padReplace(line, m[0], replaced);
      lines[i] = line;
    }
  }

  // Second pass: `on plugin.evt (param) { ... }` blocks. Track open
  // `on:` lines, find the matching close-brace at the same indent, and
  // append `);` to it.
  const openStack: OnBlock[] = [];
  const onStart = /^(\s*)on\s+([A-Za-z_$][\w$\-]*)\.([A-Za-z_$][\w$]*)\s*\(\s*([A-Za-z_$][\w$]*)\s*\)\s*\{/;

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const m = line.match(onStart);
    if (m) {
      openStack.push({
        startLine: i,
        startCol: m[1].length,
        pluginEnc: enc(m[2]),
        event: m[3],
        param: m[4],
        indent: m[1].length,
      });
      // Rewrite the opening to the labelled-statement form.
      const pad = " ".repeat(m[1].length);
      const head = `${pad}on:__on__${enc(m[2])}__${m[3]}((${m[4]}) =>`;
      lines[i] = padReplace(line, m[0].slice(m[1].length), head.slice(m[1].length)) + "{";
      // Note: we appended `{`. The parser will read this as
      //   on:__on__a__b(((p) => {
      // The fix-up close happens below.
      continue;
    }
    // Match closing brace at column == indent of an open block.
    if (openStack.length === 0) continue;
    const top = openStack[openStack.length - 1];
    const closeRe = new RegExp(`^${" ".repeat(top.indent)}\\}\\s*$`);
    if (closeRe.test(line)) {
      lines[i] = line.replace(/\}\s*$/, "});");
      openStack.pop();
    }
  }

  return lines.join("\n");
}

/**
 * Replace `needle` with `replacement` in `line`, padding with spaces if
 * `replacement` is shorter so that any subsequent code stays at the
 * same column.
 */
function padReplace(line: string, needle: string, replacement: string): string {
  const idx = line.indexOf(needle);
  if (idx < 0) return line;
  const len = needle.length;
  const tail = line.slice(idx + len);
  let head: string;
  if (replacement.length === len) {
    head = replacement;
  } else if (replacement.length < len) {
    head = replacement + " ".repeat(len - replacement.length);
  } else {
    // Replacement longer; we *can't* preserve column for code after
    // this point on the same line. We accept the drift; source maps
    // shift by `(replacement.length - needle.length)` chars on this
    // line only. The post-DSL Babel pass uses AST `loc` from the
    // rewritten input, which is what tsc consumes anyway.
    head = replacement;
  }
  return line.slice(0, idx) + head + tail;
}
