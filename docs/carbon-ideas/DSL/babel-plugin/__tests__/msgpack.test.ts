import { test } from "node:test";
import { strict as assert } from "node:assert";
import { encode, decode } from "../../runtime/src/msgpack";

function roundtrip<T>(v: T): T {
  return decode(encode(v)) as T;
}

test("primitives", () => {
  assert.equal(roundtrip(null), null);
  assert.equal(roundtrip(true), true);
  assert.equal(roundtrip(false), false);
  assert.equal(roundtrip(0), 0);
  assert.equal(roundtrip(127), 127);
  assert.equal(roundtrip(-32), -32);
  assert.equal(roundtrip(65535), 65535);
  assert.equal(roundtrip(-2_000_000_000), -2_000_000_000);
  assert.equal(roundtrip(3.14), 3.14);
  assert.equal(roundtrip("hello"), "hello");
});

test("array + object", () => {
  const v = { kind: "ready", values: [1, 2, 3], nested: { a: true } };
  assert.deepEqual(roundtrip(v), v);
});

test("Float32Array via ext-32", () => {
  const f = new Float32Array([1.5, -2.25, 3.125]);
  const round = roundtrip(f);
  assert.ok(round instanceof Float32Array);
  assert.deepEqual(Array.from(round), Array.from(f));
});

test("Uint8Array as bin", () => {
  const u = new Uint8Array([1, 2, 3, 250]);
  const round = roundtrip(u);
  assert.ok(round instanceof Uint8Array);
  assert.deepEqual(Array.from(round as Uint8Array), Array.from(u));
});
