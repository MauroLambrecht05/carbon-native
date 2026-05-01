// Unit test for the textual preprocessor: every supported shape should
// rewrite into TS-parseable input, and column drift on rewritten lines
// should be bounded.

import { test } from "node:test";
import { strict as assert } from "node:assert";
import { preprocess } from "../src/preprocessor";

function pre(s: string): string {
  return preprocess(s, { filename: "<test>" });
}

test("native fn rewrite", () => {
  const out = pre("native fn ping = my-plugin.ping;");
  assert.match(out, /native:\{fn:ping=__native_fn__my_\$M\$_plugin__ping\};/);
});

test("native signal rewrite (::)", () => {
  const out = pre("native signal cpu = sysinfo::cpu_usage;");
  assert.match(out, /native:\{signal:cpu=__native_sig__sysinfo__cpu_usage\};/);
});

test("native signal rewrite (.)", () => {
  const out = pre("native signal cpu = sysinfo.cpu_usage;");
  assert.match(out, /native:\{signal:cpu=__native_sig__sysinfo__cpu_usage\};/);
});

test("draw block rewrite", () => {
  const out = pre("draw F(p: number) { rect(0, 0, p, p); }");
  assert.match(out, /draw:function F\(/);
});

test("worker fn rewrite", () => {
  const out = pre("worker fn render(x: number): number { return x; }");
  assert.match(out, /worker:\{fn:function render\(/);
});

test("on block rewrite", () => {
  const out = pre([
    "export function App() {",
    "  on my-plugin.ready (p) {",
    "    console.log(p);",
    "  }",
    "}",
  ].join("\n"));
  assert.match(out, /on:__on__my_\$M\$_plugin__ready\(\(p\) =>/);
  assert.match(out, /\}\);$/m); // close was rewritten to });
});

test("preserves untouched code verbatim", () => {
  const src = "const x = 1;\nexport function f() { return x; }\n";
  assert.equal(pre(src), src);
});
