// Tiny msgpack subset, sufficient for worker IPC payloads.
//
// We support: nil, bool, int (fix/u8/u16/u32/i64), float64, str, bin,
// array, map, plus typed-array Float32Array/Float64Array as ext (-1).
//
// The implementation is small and unrolled-by-type rather than DRY; the
// trade-off favours readability. Encoder allocates a contiguous buffer
// in two passes (size pass, write pass) so we hand the engine one
// Uint8Array without mid-encode reallocations.

export function encode(value: unknown): Uint8Array {
  const size = sizeOf(value);
  const out = new Uint8Array(size);
  const dv = new DataView(out.buffer);
  writeValue(value, out, dv, 0);
  return out;
}

export function decode(bytes: Uint8Array): unknown {
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const [v] = readValue(bytes, dv, 0);
  return v;
}

const TXT_ENCODER = new TextEncoder();
const TXT_DECODER = new TextDecoder("utf-8");

function sizeOf(v: unknown): number {
  if (v === null || v === undefined) return 1;
  if (typeof v === "boolean") return 1;
  if (typeof v === "number") {
    if (Number.isInteger(v)) {
      if (v >= 0 && v <= 0x7f) return 1;
      if (v < 0 && v >= -0x20) return 1;
      if (v >= -0x80 && v <= 0x7f) return 2;
      if (v >= -0x8000 && v <= 0x7fff) return 3;
      if (v >= -0x80000000 && v <= 0x7fffffff) return 5;
      return 9; // i64
    }
    return 9; // float64
  }
  if (typeof v === "bigint") return 9;
  if (typeof v === "string") {
    const len = TXT_ENCODER.encode(v).byteLength;
    if (len <= 0x1f) return 1 + len;
    if (len <= 0xff) return 2 + len;
    if (len <= 0xffff) return 3 + len;
    return 5 + len;
  }
  if (v instanceof Uint8Array) {
    const len = v.byteLength;
    if (len <= 0xff) return 2 + len;
    if (len <= 0xffff) return 3 + len;
    return 5 + len;
  }
  if (Array.isArray(v)) {
    let s = v.length <= 15 ? 1 : v.length <= 0xffff ? 3 : 5;
    for (const item of v) s += sizeOf(item);
    return s;
  }
  if (v instanceof Float32Array || v instanceof Float64Array) {
    // ext family: header(2) + type(1) + payload
    const payload = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
    return 2 + 1 + 4 + payload.byteLength; // ext32 for simplicity
  }
  if (typeof v === "object") {
    const keys = Object.keys(v as Record<string, unknown>);
    let s = keys.length <= 15 ? 1 : keys.length <= 0xffff ? 3 : 5;
    for (const k of keys) {
      s += sizeOf(k);
      s += sizeOf((v as Record<string, unknown>)[k]);
    }
    return s;
  }
  throw new TypeError(`msgpack: unsupported type ${typeof v}`);
}

function writeValue(v: unknown, out: Uint8Array, dv: DataView, off: number): number {
  if (v === null || v === undefined) { out[off] = 0xc0; return off + 1; }
  if (v === false) { out[off] = 0xc2; return off + 1; }
  if (v === true)  { out[off] = 0xc3; return off + 1; }

  if (typeof v === "number" && Number.isInteger(v)) {
    if (v >= 0 && v <= 0x7f) { out[off] = v; return off + 1; }
    if (v < 0 && v >= -0x20) { out[off] = 0xe0 | (v + 32); return off + 1; }
    if (v >= -0x80 && v <= 0x7f) { out[off] = 0xd0; dv.setInt8(off + 1, v); return off + 2; }
    if (v >= -0x8000 && v <= 0x7fff) { out[off] = 0xd1; dv.setInt16(off + 1, v, false); return off + 3; }
    if (v >= -0x80000000 && v <= 0x7fffffff) { out[off] = 0xd2; dv.setInt32(off + 1, v, false); return off + 5; }
    out[off] = 0xd3;
    dv.setBigInt64(off + 1, BigInt(v), false);
    return off + 9;
  }
  if (typeof v === "number") {
    out[off] = 0xcb;
    dv.setFloat64(off + 1, v, false);
    return off + 9;
  }
  if (typeof v === "bigint") {
    out[off] = 0xd3;
    dv.setBigInt64(off + 1, v, false);
    return off + 9;
  }
  if (typeof v === "string") {
    const bytes = TXT_ENCODER.encode(v);
    const len = bytes.byteLength;
    if (len <= 0x1f) { out[off] = 0xa0 | len; out.set(bytes, off + 1); return off + 1 + len; }
    if (len <= 0xff) { out[off] = 0xd9; out[off + 1] = len; out.set(bytes, off + 2); return off + 2 + len; }
    if (len <= 0xffff) { out[off] = 0xda; dv.setUint16(off + 1, len, false); out.set(bytes, off + 3); return off + 3 + len; }
    out[off] = 0xdb; dv.setUint32(off + 1, len, false); out.set(bytes, off + 5); return off + 5 + len;
  }
  if (v instanceof Uint8Array) {
    const len = v.byteLength;
    if (len <= 0xff) { out[off] = 0xc4; out[off + 1] = len; out.set(v, off + 2); return off + 2 + len; }
    if (len <= 0xffff) { out[off] = 0xc5; dv.setUint16(off + 1, len, false); out.set(v, off + 3); return off + 3 + len; }
    out[off] = 0xc6; dv.setUint32(off + 1, len, false); out.set(v, off + 5); return off + 5 + len;
  }
  if (Array.isArray(v)) {
    const len = v.length;
    if (len <= 15) { out[off] = 0x90 | len; off += 1; }
    else if (len <= 0xffff) { out[off] = 0xdc; dv.setUint16(off + 1, len, false); off += 3; }
    else { out[off] = 0xdd; dv.setUint32(off + 1, len, false); off += 5; }
    for (const item of v) off = writeValue(item, out, dv, off);
    return off;
  }
  if (v instanceof Float32Array || v instanceof Float64Array) {
    const payload = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
    out[off] = 0xc9; // ext 32
    dv.setUint32(off + 1, payload.byteLength, false);
    out[off + 5] = v instanceof Float32Array ? 0xfe : 0xfd; // type tag
    out.set(payload, off + 6);
    return off + 6 + payload.byteLength;
  }
  if (typeof v === "object") {
    const keys = Object.keys(v as Record<string, unknown>);
    const len = keys.length;
    if (len <= 15) { out[off] = 0x80 | len; off += 1; }
    else if (len <= 0xffff) { out[off] = 0xde; dv.setUint16(off + 1, len, false); off += 3; }
    else { out[off] = 0xdf; dv.setUint32(off + 1, len, false); off += 5; }
    for (const k of keys) {
      off = writeValue(k, out, dv, off);
      off = writeValue((v as Record<string, unknown>)[k], out, dv, off);
    }
    return off;
  }
  throw new TypeError(`msgpack: unsupported type ${typeof v}`);
}

function readValue(buf: Uint8Array, dv: DataView, off: number): [unknown, number] {
  const tag = buf[off++];
  if (tag <= 0x7f) return [tag, off];
  if (tag >= 0xe0) return [tag - 256, off];
  if (tag >= 0x80 && tag <= 0x8f) return readMap(tag - 0x80, buf, dv, off);
  if (tag >= 0x90 && tag <= 0x9f) return readArray(tag - 0x90, buf, dv, off);
  if (tag >= 0xa0 && tag <= 0xbf) return readStr(tag - 0xa0, buf, off);

  switch (tag) {
    case 0xc0: return [null, off];
    case 0xc2: return [false, off];
    case 0xc3: return [true, off];
    case 0xc4: { const len = buf[off++]; return [buf.slice(off, off + len), off + len]; }
    case 0xc5: { const len = dv.getUint16(off, false); return [buf.slice(off + 2, off + 2 + len), off + 2 + len]; }
    case 0xc6: { const len = dv.getUint32(off, false); return [buf.slice(off + 4, off + 4 + len), off + 4 + len]; }
    case 0xc9: {
      const len = dv.getUint32(off, false);
      const type = buf[off + 4];
      const data = buf.slice(off + 5, off + 5 + len);
      const ab = data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength);
      const view = type === 0xfe ? new Float32Array(ab) : new Float64Array(ab);
      return [view, off + 5 + len];
    }
    case 0xca: { const v = dv.getFloat32(off, false); return [v, off + 4]; }
    case 0xcb: { const v = dv.getFloat64(off, false); return [v, off + 8]; }
    case 0xcc: return [buf[off], off + 1];
    case 0xcd: return [dv.getUint16(off, false), off + 2];
    case 0xce: return [dv.getUint32(off, false), off + 4];
    case 0xcf: return [dv.getBigUint64(off, false), off + 8];
    case 0xd0: return [dv.getInt8(off), off + 1];
    case 0xd1: return [dv.getInt16(off, false), off + 2];
    case 0xd2: return [dv.getInt32(off, false), off + 4];
    case 0xd3: { const v = dv.getBigInt64(off, false); return [v, off + 8]; }
    case 0xd9: { const len = buf[off++]; return readStr(len, buf, off); }
    case 0xda: { const len = dv.getUint16(off, false); return readStr(len, buf, off + 2); }
    case 0xdb: { const len = dv.getUint32(off, false); return readStr(len, buf, off + 4); }
    case 0xdc: { const len = dv.getUint16(off, false); return readArray(len, buf, dv, off + 2); }
    case 0xdd: { const len = dv.getUint32(off, false); return readArray(len, buf, dv, off + 4); }
    case 0xde: { const len = dv.getUint16(off, false); return readMap(len, buf, dv, off + 2); }
    case 0xdf: { const len = dv.getUint32(off, false); return readMap(len, buf, dv, off + 4); }
  }
  throw new Error(`msgpack: unknown tag 0x${tag.toString(16)} at ${off - 1}`);
}

function readStr(len: number, buf: Uint8Array, off: number): [string, number] {
  return [TXT_DECODER.decode(buf.subarray(off, off + len)), off + len];
}
function readArray(len: number, buf: Uint8Array, dv: DataView, off: number): [unknown[], number] {
  const out = new Array(len);
  for (let i = 0; i < len; i++) { const [v, n] = readValue(buf, dv, off); out[i] = v; off = n; }
  return [out, off];
}
function readMap(len: number, buf: Uint8Array, dv: DataView, off: number): [Record<string, unknown>, number] {
  const out: Record<string, unknown> = {};
  for (let i = 0; i < len; i++) {
    const [k, n1] = readValue(buf, dv, off);
    const [v, n2] = readValue(buf, dv, n1);
    out[String(k)] = v;
    off = n2;
  }
  return [out, off];
}
