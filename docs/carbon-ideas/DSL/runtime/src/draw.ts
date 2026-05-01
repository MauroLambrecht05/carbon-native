// Op encoding + DrawList implementation.
//
// A `DrawList` is a thunk: it carries the user's `build($)` callback
// and re-runs it on each paint pass to produce a fresh op stream. The
// stream is encoded as a flat Uint32Array (32-byte stride per op) plus
// side tables for paint, text, path, and image references. See
// docs/08-draw-blocks.md for the full layout.

import { DrawNode, mountDrawList, type AssetHandle } from "@carbon/runtime";

// ---------- Public types ----------

export interface PaintOpts {
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  alpha?: number;
}

export interface TextOpts extends PaintOpts {
  font?: string;
  size?: number;
  weight?: number;
}

export interface ImageOpts {
  w?: number;
  h?: number;
  alpha?: number;
}

export interface PathBuilder {
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  quadTo(cx: number, cy: number, x: number, y: number): void;
  cubicTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
  close(): void;
}

export interface DrawBuilder {
  rect(x: number, y: number, w: number, h: number, opts?: PaintOpts): void;
  circle(x: number, y: number, r: number, opts?: PaintOpts): void;
  oval(x: number, y: number, w: number, h: number, opts?: PaintOpts): void;
  line(x1: number, y1: number, x2: number, y2: number, opts?: PaintOpts): void;
  arc(x: number, y: number, w: number, h: number, startDeg: number, sweepDeg: number, opts?: PaintOpts): void;
  path(build: (p: PathBuilder) => void, opts?: PaintOpts): void;
  text(x: number, y: number, str: string, opts?: TextOpts): void;
  image(x: number, y: number, src: AssetHandle, opts?: ImageOpts): void;
  clip(x: number, y: number, w: number, h: number): void;
  unclip(): void;
  transform(matrix: readonly number[]): void;
  push(): void;
  pop(): void;
  /** Inline another draw block's ops under the current paint pass. */
  subdraw(other: (props: any) => DrawList, ...args: unknown[]): void;
}

// ---------- Op stream layout ----------

const OP_RECT      = 0x01;
const OP_CIRCLE    = 0x02;
const OP_OVAL      = 0x03;
const OP_LINE      = 0x04;
const OP_ARC       = 0x05;
const OP_PATH      = 0x06;
const OP_TEXT      = 0x07;
const OP_IMAGE     = 0x08;
const OP_CLIP      = 0x09;
const OP_UNCLIP    = 0x0A;
const OP_XFORM     = 0x0B;
const OP_PUSH      = 0x0C;
const OP_POP       = 0x0D;
const OP_SUBDRAW   = 0x10;

const STRIDE = 8; // u32 words per op slot — gives us 32 bytes incl. opcode header

interface BuiltStream {
  ops: Uint32Array;
  /** Byte length actually used (slots * STRIDE * 4). */
  used: number;
  paints: Paint[];
  strings: string[];
  paths: PathRecord[];
  textStyles: TextStyle[];
  images: AssetHandle[];
  subdrawLists: DrawList[];
}

interface Paint {
  fill: number;          // RGBA u32, premultiplied
  stroke: number;
  strokeWidth: number;
  alpha: number;
}
interface TextStyle {
  font: number;          // string-table id
  size: number;
  weight: number;
  paint: number;         // index into paints
}
interface PathRecord {
  /** Verb sequence: 0=move 1=line 2=quad 3=cubic 4=close. */
  verbs: Uint8Array;
  /** Coords interleaved per the verb's arity. */
  coords: Float32Array;
}

// ---------- Builder implementation ----------

class StreamBuilder implements DrawBuilder {
  private ops = new Uint32Array(64 * STRIDE);
  private slot = 0;
  private paints: Paint[] = [];
  private strings: string[] = [];
  private textStyles: TextStyle[] = [];
  private paths: PathRecord[] = [];
  private images: AssetHandle[] = [];
  private subdrawLists: DrawList[] = [];

  rect(x: number, y: number, w: number, h: number, opts?: PaintOpts): void {
    const p = this.paint(opts);
    this.write(OP_RECT, [x, y, w, h], [p]);
  }
  circle(x: number, y: number, r: number, opts?: PaintOpts): void {
    const p = this.paint(opts);
    this.write(OP_CIRCLE, [x, y, r], [p]);
  }
  oval(x: number, y: number, w: number, h: number, opts?: PaintOpts): void {
    const p = this.paint(opts);
    this.write(OP_OVAL, [x, y, w, h], [p]);
  }
  line(x1: number, y1: number, x2: number, y2: number, opts?: PaintOpts): void {
    const p = this.paint(opts);
    this.write(OP_LINE, [x1, y1, x2, y2], [p]);
  }
  arc(x: number, y: number, w: number, h: number, startDeg: number, sweepDeg: number, opts?: PaintOpts): void {
    const p = this.paint(opts);
    this.write(OP_ARC, [x, y, w, h, startDeg, sweepDeg], [p]);
  }
  path(build: (p: PathBuilder) => void, opts?: PaintOpts): void {
    const rec: { verbs: number[]; coords: number[] } = { verbs: [], coords: [] };
    const pb: PathBuilder = {
      moveTo(x, y) { rec.verbs.push(0); rec.coords.push(x, y); },
      lineTo(x, y) { rec.verbs.push(1); rec.coords.push(x, y); },
      quadTo(cx, cy, x, y) { rec.verbs.push(2); rec.coords.push(cx, cy, x, y); },
      cubicTo(c1x, c1y, c2x, c2y, x, y) { rec.verbs.push(3); rec.coords.push(c1x, c1y, c2x, c2y, x, y); },
      close() { rec.verbs.push(4); },
    };
    build(pb);
    const id = this.paths.length;
    this.paths.push({
      verbs: Uint8Array.from(rec.verbs),
      coords: Float32Array.from(rec.coords),
    });
    const p = this.paint(opts);
    this.write(OP_PATH, [], [id, p]);
  }
  text(x: number, y: number, str: string, opts?: TextOpts): void {
    const sid = this.intern(str);
    const tsid = this.textStyle(opts);
    this.write(OP_TEXT, [x, y], [sid, tsid]);
  }
  image(x: number, y: number, src: AssetHandle, opts?: ImageOpts): void {
    const id = this.images.length;
    this.images.push(src);
    this.write(OP_IMAGE, [x, y, opts?.w ?? 0, opts?.h ?? 0, opts?.alpha ?? 1], [id]);
  }
  clip(x: number, y: number, w: number, h: number): void {
    this.write(OP_CLIP, [x, y, w, h], []);
  }
  unclip(): void {
    this.write(OP_UNCLIP, [], []);
  }
  transform(matrix: readonly number[]): void {
    if (matrix.length !== 6) throw new Error("transform requires 6 entries (3x3 affine)");
    this.write(OP_XFORM, matrix as number[], []);
  }
  push(): void { this.write(OP_PUSH, [], []); }
  pop(): void { this.write(OP_POP, [], []); }
  subdraw(other: (props: any) => DrawList, ...args: unknown[]): void {
    const list = other(...args);
    const id = this.subdrawLists.length;
    this.subdrawLists.push(list);
    this.write(OP_SUBDRAW, [], [id]);
  }

  finish(): BuiltStream {
    return {
      ops: this.ops.subarray(0, this.slot * STRIDE),
      used: this.slot * STRIDE * 4,
      paints: this.paints,
      strings: this.strings,
      paths: this.paths,
      textStyles: this.textStyles,
      images: this.images,
      subdrawLists: this.subdrawLists,
    };
  }

  private write(opcode: number, floats: number[], ints: number[]): void {
    this.ensure(1);
    const base = this.slot * STRIDE;
    this.ops[base] = opcode;
    // Floats are bit-cast into u32 slots starting at base+1. Remaining
    // ints follow. We use a Float32 view sharing the underlying buffer
    // for the cast.
    const f = new Float32Array(this.ops.buffer, this.ops.byteOffset + (base + 1) * 4, STRIDE - 1);
    for (let i = 0; i < floats.length; i++) f[i] = floats[i];
    for (let i = 0; i < ints.length; i++) {
      this.ops[base + 1 + floats.length + i] = ints[i] >>> 0;
    }
    this.slot++;
  }

  private ensure(n: number): void {
    if ((this.slot + n) * STRIDE <= this.ops.length) return;
    const grown = new Uint32Array(Math.max(this.ops.length * 2, (this.slot + n) * STRIDE));
    grown.set(this.ops);
    this.ops = grown;
  }

  private paint(opts?: PaintOpts): number {
    const p: Paint = {
      fill: parseColor(opts?.fill),
      stroke: parseColor(opts?.stroke),
      strokeWidth: opts?.strokeWidth ?? 0,
      alpha: opts?.alpha ?? 1,
    };
    // Intern by struct equality (small N; linear is fine).
    for (let i = 0; i < this.paints.length; i++) {
      const q = this.paints[i];
      if (q.fill === p.fill && q.stroke === p.stroke && q.strokeWidth === p.strokeWidth && q.alpha === p.alpha) return i;
    }
    this.paints.push(p);
    return this.paints.length - 1;
  }
  private textStyle(opts?: TextOpts): number {
    const ts: TextStyle = {
      font: this.intern(opts?.font ?? "system-ui"),
      size: opts?.size ?? 14,
      weight: opts?.weight ?? 400,
      paint: this.paint(opts),
    };
    for (let i = 0; i < this.textStyles.length; i++) {
      const q = this.textStyles[i];
      if (q.font === ts.font && q.size === ts.size && q.weight === ts.weight && q.paint === ts.paint) return i;
    }
    this.textStyles.push(ts);
    return this.textStyles.length - 1;
  }
  private intern(s: string): number {
    for (let i = 0; i < this.strings.length; i++) if (this.strings[i] === s) return i;
    this.strings.push(s);
    return this.strings.length - 1;
  }
}

/**
 * Parse a CSS color string into a premultiplied RGBA u32. Supports
 * `#rgb`, `#rrggbb`, `#rrggbbaa`, and `rgb(...)` / `rgba(...)`. Returns
 * 0 (transparent black) for unsupported inputs — paint with no color
 * is a noop in the engine.
 */
export function parseColor(c: string | undefined): number {
  if (!c) return 0;
  const s = c.trim().toLowerCase();
  if (s.startsWith("#")) {
    const hex = s.slice(1);
    if (hex.length === 3) {
      const r = parseInt(hex[0] + hex[0], 16);
      const g = parseInt(hex[1] + hex[1], 16);
      const b = parseInt(hex[2] + hex[2], 16);
      return packRgba(r, g, b, 255);
    }
    if (hex.length === 6) {
      return packRgba(parseInt(hex.slice(0, 2), 16), parseInt(hex.slice(2, 4), 16), parseInt(hex.slice(4, 6), 16), 255);
    }
    if (hex.length === 8) {
      return packRgba(parseInt(hex.slice(0, 2), 16), parseInt(hex.slice(2, 4), 16), parseInt(hex.slice(4, 6), 16), parseInt(hex.slice(6, 8), 16));
    }
    return 0;
  }
  const m = /rgba?\(([^)]+)\)/.exec(s);
  if (m) {
    const parts = m[1].split(",").map((p) => p.trim());
    const r = clamp255(parseFloat(parts[0]));
    const g = clamp255(parseFloat(parts[1]));
    const b = clamp255(parseFloat(parts[2]));
    const a = parts[3] != null ? Math.round(parseFloat(parts[3]) * 255) : 255;
    return packRgba(r, g, b, a);
  }
  return 0;
}
function clamp255(n: number): number { return Math.max(0, Math.min(255, Math.round(n))); }
function packRgba(r: number, g: number, b: number, a: number): number {
  // Premultiplied; engine wants alpha-premultiplied inputs.
  const af = a / 255;
  const rp = Math.round(r * af);
  const gp = Math.round(g * af);
  const bp = Math.round(b * af);
  return ((a & 0xff) << 24 | (rp & 0xff) << 16 | (gp & 0xff) << 8 | (bp & 0xff)) >>> 0;
}

// ---------- DrawList — handed to the runtime ----------

export class DrawList {
  static from(build: ($: DrawBuilder) => void): DrawList {
    return new DrawList(build);
  }

  private constructor(private readonly _build: ($: DrawBuilder) => void) {}

  /**
   * Materialise the op stream. Called by the runtime each frame the
   * parent DrawNode repaints. The result is transferred to the engine
   * via `mountDrawList`.
   */
  materialise(): BuiltStream {
    const sb = new StreamBuilder();
    this._build(sb);
    return sb.finish();
  }
}

export function __drawList(build: ($: DrawBuilder) => void): DrawNode {
  // The runtime owns a `DrawNode` per `<View>` parent. `mountDrawList`
  // registers our list with that node and returns the node so JSX can
  // mount it as a child.
  return mountDrawList(DrawList.from(build));
}

// Re-export for tests.
export { OP_RECT, OP_CIRCLE, OP_OVAL, OP_LINE, OP_ARC, OP_PATH, OP_TEXT, OP_IMAGE, OP_CLIP, OP_UNCLIP, OP_XFORM, OP_PUSH, OP_POP, OP_SUBDRAW, STRIDE };
