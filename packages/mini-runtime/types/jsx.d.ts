// Augments solid-js's JSX namespace with carbon-mini's intrinsic elements
// and their prop schemas. Reference this file from your project's tsconfig:
//
//   { "compilerOptions": { "types": ["carbon-mini-runtime/types"] } }

import "solid-js";

declare module "solid-js" {
  namespace JSX {
    interface IntrinsicElements {
      view: ViewProps;
      text: TextProps;
      button: ButtonProps;
      canvas: CanvasProps;
    }
  }
}

// ─── Style schema ─────────────────────────────────────────────────────────
// What our paint pipeline understands today. Anything not in this list will
// land at the runtime as a generic prop and be silently ignored at paint.
// Phase 1B will expand this. For now: flexbox + colors + typography + shape.

export interface CarbonStyle {
  // Layout
  width?: number | string;
  height?: number | string;
  padding?: number;
  "padding-top"?: number;
  "padding-right"?: number;
  "padding-bottom"?: number;
  "padding-left"?: number;
  margin?: number;
  "margin-top"?: number;
  "margin-right"?: number;
  "margin-bottom"?: number;
  "margin-left"?: number;
  gap?: number;

  // Flex
  display?: "flex";
  "flex-direction"?: "row" | "column" | "row-reverse" | "column-reverse";
  "justify-content"?: "flex-start" | "flex-end" | "center" | "space-between" | "space-around" | "space-evenly";
  "align-items"?: "flex-start" | "flex-end" | "center" | "stretch" | "baseline";
  "flex-grow"?: number;
  "flex-shrink"?: number;
  "flex-basis"?: number | string;

  // Box
  background?: string;
  "border-radius"?: number;
  "border-width"?: number;
  "border-color"?: string;
  opacity?: number;

  // Typography (text nodes only, ignored on view/button containers)
  color?: string;
  "font-size"?: number;
  "font-weight"?: number | "normal" | "bold";
  "text-align"?: "left" | "center" | "right";
}

// ─── Common event types ───────────────────────────────────────────────────
export interface ClickEvent {
  id: number;
}

interface CommonProps {
  /** Inline style. Carbon parses this at build/runtime; not browser CSS. */
  style?: CarbonStyle;
  /** Tailwind utility classes. Compiled by @carbon/vite-plugin-tailwind at
   * build time into a precompiled style lookup; safe to use at runtime
   * but with no compile-time check today. */
  class?: string;
  className?: string;
  /** Mark a node clickable; receives a ClickEvent on press. */
  onClick?: (e: ClickEvent) => void;
  children?: any;
}

export interface ViewProps extends CommonProps {}

export interface TextProps extends CommonProps {
  /** Text content can be passed via children for reactivity, OR as `text=""` for static. */
}

export interface ButtonProps extends CommonProps {
  disabled?: boolean;
}

/** Phase 1 GPU-backed offscreen canvas. The Rust runtime creates a
 *  wgpu surface lazily on the first time both `width` and `height`
 *  are set, and tears it down when the element unmounts. Inside the
 *  scene tree the canvas lays out exactly like a fixed-size view of
 *  `width × height` device pixels.
 *
 *  Phase 1 imperative API (called via the host bindings declared in
 *  `carbon-mini-runtime/src/index.ts`):
 *    - __carbon_canvas_clear(id, r, g, b, a)
 *  Phase 2 will add real draw commands.
 */
export interface CanvasProps extends CommonProps {
  /** Canvas pixel width. */
  width: number;
  /** Canvas pixel height. */
  height: number;
  /** Called once when the wgpu surface is created. The id is what
   *  Phase 1 callers pass to `__carbon_canvas_clear` etc. */
  onReady?: (info: { id: number }) => void;
  /** Imperative escape hatch for callers that want the CmNode
   *  (which carries `canvasId`) directly. Solid invokes this with
   *  the renderer's node — the type is intentionally `any` so
   *  user code doesn't import internals. */
  ref?: (node: any) => void;
}
