import { test } from "node:test";
import { strict as assert } from "node:assert";
import { PermissionSet } from "../src/permission-set";

test("normalises trailing slash", () => {
  const set = new PermissionSet();
  set.add("net:https://api.example.com/", { kind: "direct" });
  set.add("net:https://api.example.com",  { kind: "direct" });
  assert.deepEqual(set.all(), ["net:https://api.example.com"]);
});

test("rejects unknown category", () => {
  const set = new PermissionSet();
  const r = set.add("foo:bar", { kind: "direct" });
  assert.match(r, /^!unknown permission category 'foo'/);
});

test("subsumes narrow path under wildcard", () => {
  const set = new PermissionSet();
  set.add("fs:read:*", { kind: "direct" });
  set.add("fs:read:./assets", { kind: "direct" });
  assert.deepEqual(set.effective(), ["fs:read:*"]);
  assert.deepEqual(set.all(), ["fs:read:*", "fs:read:./assets"]);
});

test("rejects double-colon typo", () => {
  const set = new PermissionSet();
  const r = set.add("fs::read:x", { kind: "direct" });
  assert.match(r, /expected single ':'/);
});
