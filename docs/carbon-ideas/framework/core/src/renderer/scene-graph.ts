// =============================================================================
// scene-graph.ts — typed handles around engine nodes.
//
// These classes are wafer-thin: every method translates directly to one FFI
// call via the host. We intentionally do not cache values on the JS side
// (e.g. a "current text content" field) — caching introduces consistency bugs
// and the engine already has the truth.
//
// Why classes (not plain functions or interface objects):
//   - `instanceof` discriminates Portal/Sheet from regular Views without a
//     tagged-union switch in the renderer.
//   - The handle is private-ish; we expose it via `handle` for FFI escape
//     hatches but new code should go through methods.
//   - Subclassing makes per-kind setters strongly typed (TextNode.setContent,
//     not a generic ViewNode.set).
// =============================================================================

import type { Node } from "../types";
import type { NodeHandle, AssetHandle, StyleValue, DrawOp } from "../runtime/protocol";
import { getHost } from "../runtime/host";

abstract class BaseNode implements Node {
  constructor(public readonly handle: NodeHandle) {}
  destroy(): void {
    getHost().destroyNode(this.handle);
  }
}

export class ViewNode extends BaseNode {
  static create(): ViewNode {
    return new ViewNode(getHost().createNode("View"));
  }
  appendChild(child: Node): void {
    getHost().appendChild(this.handle, child.handle);
  }
  insertBefore(child: Node, before: Node): void {
    getHost().insertBefore(this.handle, child.handle, before.handle);
  }
  removeChild(child: Node): void {
    getHost().removeChild(this.handle, child.handle);
  }
  setStyle(key: string, value: StyleValue): void {
    getHost().setStyle(this.handle, key, value);
  }
}

export class TextNode extends BaseNode {
  static create(): TextNode {
    return new TextNode(getHost().createNode("Text"));
  }
  setContent(content: string): void {
    getHost().setText(this.handle, content);
  }
  setStyle(key: string, value: StyleValue): void {
    getHost().setStyle(this.handle, key, value);
  }
}

export class ImageNode extends BaseNode {
  static create(): ImageNode {
    return new ImageNode(getHost().createNode("Image"));
  }
  setSrc(asset: AssetHandle): void {
    getHost().setImageSrc(this.handle, asset);
  }
  setStyle(key: string, value: StyleValue): void {
    getHost().setStyle(this.handle, key, value);
  }
}

export class DrawNode extends BaseNode {
  static create(): DrawNode {
    return new DrawNode(getHost().createNode("Draw"));
  }
  setOps(ops: ReadonlyArray<DrawOp>): void {
    getHost().setDrawOps(this.handle, ops);
  }
}

export class PortalNode extends BaseNode {
  static create(): PortalNode {
    return new PortalNode(getHost().createNode("Portal"));
  }
  appendChild(child: Node): void {
    getHost().appendChild(this.handle, child.handle);
  }
  removeChild(child: Node): void {
    getHost().removeChild(this.handle, child.handle);
  }
}

export class SheetNode extends BaseNode {
  static create(): SheetNode {
    return new SheetNode(getHost().createNode("Sheet"));
  }
  appendChild(child: Node): void {
    getHost().appendChild(this.handle, child.handle);
  }
  setStyle(key: string, value: StyleValue): void {
    getHost().setStyle(this.handle, key, value);
  }
}

/** Discriminator type used by the renderer's prop-binding logic. */
export type AnyNode = ViewNode | TextNode | ImageNode | DrawNode | PortalNode | SheetNode;
