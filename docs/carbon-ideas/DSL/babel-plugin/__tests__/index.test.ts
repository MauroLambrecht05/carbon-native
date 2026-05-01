// Top-level test: discover all fixtures and run each.
//
// Wired to node:test so it runs without an extra dep. The Carbon CLI's
// pnpm script entry is:
//
//   node --test --experimental-strip-types babel-plugin/__tests__/index.test.ts

import { describe as nodeDescribe, it } from "node:test";
import { strict as assert } from "node:assert";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

import { discoverFixtures, runTransform, runDiagnostic, describe as describeFx } from "./runner";

const __dirname = dirname(fileURLToPath(import.meta.url));
const FIXTURES = join(__dirname, "..", "__fixtures__");
const PROJECT_ROOT = join(__dirname, "..", "..");

const cases = discoverFixtures(FIXTURES);

nodeDescribe("Carbon DSL fixtures", () => {
  for (const c of cases) {
    it(describeFx(c), () => {
      const result = c.category === "transform"
        ? runTransform(c, PROJECT_ROOT)
        : runDiagnostic(c, PROJECT_ROOT);
      assert.ok(result.ok, result.diff);
    });
  }
});
