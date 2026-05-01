// =============================================================================
// elements.ts — built-in element constructors invoked by the JSX runtime.
//
// `<View ...>` and friends are not React components; they are direct
// constructors for engine-backed scene-graph nodes. This file maps element
// names to those constructors and applies props to them.
// =============================================================================

import { ViewNode, TextNode, ImageNode, DrawNode, PortalNode, SheetNode, type AnyNode } from "./scene-graph";
import { bindReactive, bindStyle, bindTextChildren, attachChildren, bindRef, isEventHandlerProp } from "./bind";
import { getHost } from "../runtime/host";
import { onCleanup } from "../lifecycle/hooks";
import type { Node } from "../types";
import type { AssetHandle } from "../runtime/protocol";

export type ElementName = "View" | "Text" | "Image" | "Draw" | "Portal" | "Sheet";

const noStyleHandlers = new Set(["children", "ref", "key", "style"]);

export function createElement(
  name: ElementName,
  props: Record<string, unknown>,
): AnyNode {
  switch (name) {
    case "View":   return mountView(props);
    case "Text":   return mountText(props);
    case "Image":  return mountImage(props);
    case "Draw":   return mountDraw(props);
    case "Portal": return mountPortal(props);
    case "Sheet":  return mountSheet(props);
    default:
      throw new Error(`Char: unknown element <${name as string}>`);
  }
}

function mountView(props: Record<string, unknown>): ViewNode {
  const node = ViewNode.create();
  applyCommon(node, props);
  if (props.style != null) bindStyle(node, props.style as Parameters<typeof bindStyle>[1]);
  attachChildren(node, props.children);
  return node;
}

function mountText(props: Record<string, unknown>): TextNode {
  const node = TextNode.create();
  applyCommon(node, props);
  if (props.style != null) bindStyle(node, props.style as Parameters<typeof bindStyle>[1]);
  if ("children" in props) bindTextChildren(node, props.children);
  return node;
}

function mountImage(props: Record<string, unknown>): ImageNode {
  const node = ImageNode.create();
  applyCommon(node, props);
  if (props.style != null) bindStyle(node, props.style as Parameters<typeof bindStyle>[1]);
  if (props.src != null)
    bindReactive(props.src as AssetHandle | (() => AssetHandle), (a) => node.setSrc(a));
  return node;
}

function mountDraw(props: Record<string, unknown>): DrawNode {
  const node = DrawNode.create();
  applyCommon(node, props);
  if (props.ops != null) bindReactive(props.ops as never, (ops) => node.setOps(ops as never));
  return node;
}

function mountPortal(props: Record<string, unknown>): PortalNode {
  const node = PortalNode.create();
  applyCommon(node, props);
  attachChildren(node, props.children);
  return node;
}

function mountSheet(props: Record<string, unknown>): SheetNode {
  const node = SheetNode.create();
  applyCommon(node, props);
  if (props.style != null) bindStyle(node, props.style as Parameters<typeof bindStyle>[1]);
  attachChildren(node, props.children);
  return node;
}

// Apply props that every kind shares: ref, event handlers (onPress, onHover,
// onPointerMove ...), key (no-op at the framework level — the JSX runtime
// uses keys for list reconciliation, not us).
function applyCommon(node: AnyNode, props: Record<string, unknown>): void {
  for (const key of Object.keys(props)) {
    if (noStyleHandlers.has(key)) continue;
    if (key === "children" || key === "ops" || key === "src") continue;
    if (isEventHandlerProp(key)) {
      installEventHandler(node, key, props[key] as (e: unknown) => void);
    }
  }
  if (props.ref) bindRef(node as unknown as Node, props.ref);
}

/** Translate `onPress` / `onPointerMove` / etc. into host event subscriptions
 *  scoped to this node. The naming convention: prop key `onFoo` → channel
 *  `__node::<id>::foo`. The host is responsible for producing those events
 *  (the engine translates input gestures into channel emissions). */
function installEventHandler(node: AnyNode, key: string, handler: (e: unknown) => void): void {
  const evt = key.slice(2, 3).toLowerCase() + key.slice(3);
  const channel = `__node::${node.handle}::${evt}`;
  const sub = getHost().listen(channel, handler);
  onCleanup(() => sub.unsubscribe());
}
