// =============================================================================
// jsx.ts — the JSX namespace that TypeScript looks up under
// `jsxImportSource: "@carbon/char"`. Defines what attribute shapes are valid
// on the built-in elements. User components contribute their own props via
// the standard JSX.LibraryManagedAttributes mechanism.
// =============================================================================

import type { Node } from "../types";

export namespace JSX {
  export type Element = Node;
  export type ElementChildrenAttribute = { children: unknown };

  /** Anything a child slot accepts. Single Node, list, falsy, or accessor. */
  export type Children =
    | Node
    | string
    | number
    | boolean
    | null
    | undefined
    | ReadonlyArray<Children>
    | (() => Children);

  // --- intrinsic element prop maps -----------------------------------------

  type StyleObject = Record<string, unknown>;

  interface CommonProps {
    children?: Children;
    ref?: ((node: Node) => void) | { current: Node | null };
    key?: string | number;
    style?: StyleObject | (() => StyleObject);

    // Pointer / focus / lifecycle events. Keys with `on<Cap>` shape are
    // forwarded to the host event channel; the engine emits them.
    onPress?: (e: PointerEvent) => void;
    onLongPress?: (e: PointerEvent) => void;
    onPointerDown?: (e: PointerEvent) => void;
    onPointerUp?: (e: PointerEvent) => void;
    onPointerMove?: (e: PointerEvent) => void;
    onPointerEnter?: (e: PointerEvent) => void;
    onPointerLeave?: (e: PointerEvent) => void;
    onFocus?: () => void;
    onBlur?: () => void;
    onKeyDown?: (e: KeyEvent) => void;
    onKeyUp?: (e: KeyEvent) => void;
  }

  export interface PointerEvent {
    x: number;
    y: number;
    button: number;
    buttons: number;
    pressure: number;
    target: Node;
  }
  export interface KeyEvent {
    key: string;
    code: string;
    repeat: boolean;
    modifiers: { shift: boolean; ctrl: boolean; alt: boolean; meta: boolean };
  }

  interface ViewProps extends CommonProps {}
  interface TextProps extends CommonProps {}
  interface ImageProps extends CommonProps {
    src: unknown;
  }
  interface DrawProps extends CommonProps {
    ops?: ReadonlyArray<unknown>;
  }
  interface PortalProps extends CommonProps {
    target?: "overlay" | "tooltip" | string;
  }
  interface SheetProps extends CommonProps {}

  export interface IntrinsicElements {
    View: ViewProps;
    Text: TextProps;
    Image: ImageProps;
    Draw: DrawProps;
    Portal: PortalProps;
    Sheet: SheetProps;
  }
}
