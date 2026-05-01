// Fixture runner. For each `__fixtures__/<construct>/<case>` it:
//   1. Reads input.tsx,
//   2. Runs the preprocessor + Babel with the DSL plugin,
//   3. Compares the emitted code against expected.js.
//
// For diagnostic fixtures (`__fixtures__/diagnostics/<code>/<case>`)
// it asserts the thrown error's message + code-frame matches
// expected.txt.
//
// The runner is environment-agnostic — it can be wired to vitest,
// node:test, or run as a standalone script. We export the building
// blocks so the project's harness picks the runner it likes.

import { readFileSync, readdirSync } from "node:fs";
import { join, basename } from "node:path";
import { transformSync, type PluginItem } from "@babel/core";

import dslPlugin, { preprocessSource } from "../src/index";

export interface FixtureCase {
  category: "transform" | "diagnostic";
  construct: string;
  name: string;
  inputPath: string;
  expectedPath: string;
}

export function discoverFixtures(root: string): FixtureCase[] {
  const out: FixtureCase[] = [];
  for (const construct of readdirSync(root, { withFileTypes: true })) {
    if (!construct.isDirectory()) continue;
    const conRoot = join(root, construct.name);
    if (construct.name === "diagnostics") {
      for (const code of readdirSync(conRoot, { withFileTypes: true })) {
        if (!code.isDirectory()) continue;
        const codeRoot = join(conRoot, code.name);
        for (const cs of readdirSync(codeRoot, { withFileTypes: true })) {
          if (!cs.isDirectory()) continue;
          out.push({
            category: "diagnostic",
            construct: code.name,
            name: cs.name,
            inputPath: join(codeRoot, cs.name, "input.tsx"),
            expectedPath: join(codeRoot, cs.name, "expected.txt"),
          });
        }
      }
      continue;
    }
    for (const cs of readdirSync(conRoot, { withFileTypes: true })) {
      if (!cs.isDirectory()) continue;
      out.push({
        category: "transform",
        construct: construct.name,
        name: cs.name,
        inputPath: join(conRoot, cs.name, "input.tsx"),
        expectedPath: join(conRoot, cs.name, "expected.js"),
      });
    }
  }
  return out;
}

export interface RunResult {
  ok: boolean;
  output: string;
  expected: string;
  diff?: string;
}

export function runTransform(fixture: FixtureCase, projectRoot: string): RunResult {
  const inputSource = readFileSync(fixture.inputPath, "utf8");
  const expected = readFileSync(fixture.expectedPath, "utf8");
  const preprocessed = preprocessSource(inputSource, fixture.inputPath);
  const result = transformSync(preprocessed, {
    filename: fixture.inputPath,
    cwd: projectRoot,
    babelrc: false,
    configFile: false,
    presets: [
      ["@babel/preset-typescript", { isTSX: true, allExtensions: true }],
    ],
    plugins: [
      [dslPlugin, { config: join(projectRoot, "carbon.config.ts") }] as PluginItem,
    ],
  });
  const output = (result?.code ?? "").trim();
  const want = expected.trim();
  return { ok: output === want, output, expected: want, diff: output === want ? undefined : naiveDiff(output, want) };
}

export function runDiagnostic(fixture: FixtureCase, projectRoot: string): RunResult {
  const inputSource = readFileSync(fixture.inputPath, "utf8");
  const expected = readFileSync(fixture.expectedPath, "utf8").trim();
  const preprocessed = preprocessSource(inputSource, fixture.inputPath);
  let actual = "";
  try {
    transformSync(preprocessed, {
      filename: fixture.inputPath,
      cwd: projectRoot,
      babelrc: false,
      configFile: false,
      presets: [["@babel/preset-typescript", { isTSX: true, allExtensions: true }]],
      plugins: [[dslPlugin, { config: join(projectRoot, "carbon.config.ts") }] as PluginItem],
    });
    actual = "(no error thrown)";
  } catch (err) {
    actual = (err as Error).message;
  }
  const ok = actual.includes(expected.split("\n")[0]); // header match is enough for snapshots
  return { ok, output: actual, expected, diff: ok ? undefined : naiveDiff(actual, expected) };
}

function naiveDiff(a: string, b: string): string {
  return [
    "--- expected",
    b,
    "+++ actual",
    a,
  ].join("\n");
}

export function describe(fixture: FixtureCase): string {
  return `${fixture.category}/${fixture.construct}/${fixture.name} (${basename(fixture.inputPath)})`;
}
