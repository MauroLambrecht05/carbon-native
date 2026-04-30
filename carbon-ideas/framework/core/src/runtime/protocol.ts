// =============================================================================
// protocol.ts — wire-shape types shared with the engine.
//
// These types describe the data that crosses FFI. Keep them serialisation-
// friendly (no class instances, no functions, no symbols).
// =============================================================================

/** Opaque, engine-owned node id. The framework treats it as a black box. */
export type NodeHandle = bigint & { readonly __brand: "NodeHandle" };

/** Opaque asset id resolved from a bundle hash. */
export type AssetHandle = bigint & { readonly __brand: "AssetHandle" };

/** Layout box reported by Taffy, in surface-local pixels. */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** All the value shapes a style key can carry. The engine validates per key. */
export type StyleValue =
  | number
  | string
  | boolean
  | null
  | { readonly r: number; readonly g: number; readonly b: number; readonly a: number }
  | ReadonlyArray<number>;

/** A single draw op. Builders in `draw` blocks emit these. */
export type DrawOp =
  | { readonly t: "rect"; x: number; y: number; w: number; h: number; paint: PaintOp }
  | { readonly t: "circle"; cx: number; cy: number; r: number; paint: PaintOp }
  | { readonly t: "path"; commands: ReadonlyArray<number>; paint: PaintOp }
  | { readonly t: "text"; x: number; y: number; s: string; paint: PaintOp }
  | { readonly t: "image"; x: number; y: number; w: number; h: number; asset: AssetHandle }
  | { readonly t: "clip"; x: number; y: number; w: number; h: number }
  | { readonly t: "transform"; matrix: ReadonlyArray<number> };

export interface PaintOp {
  fill?: number; // packed 0xRRGGBBAA
  stroke?: number;
  strokeWidth?: number;
  alpha?: number;
}

// Helpers used by the framework to mint branded handles. The runtime adapter
// is responsible for ensuring the bigint actually came from the engine.
export function asNodeHandle(h: bigint): NodeHandle {
  return h as NodeHandle;
}
export function asAssetHandle(h: bigint): AssetHandle {
  return h as AssetHandle;
}
