// =============================================================================
// mock-host.ts — an in-memory Host implementation. Used by tests, by SSR-style
// pre-warming, and as a reference of what a host must do.
//
// It records every mutation in a tree of `MockNode` so a test can assert on
// the resulting structure. It does not attempt to lay out or paint.
// =============================================================================

import type { Host, HostSubscription, NodeKind, FrameSignal } from "./host";
import type { NodeHandle, AssetHandle, Box, StyleValue, DrawOp } from "./protocol";
import { asNodeHandle } from "./protocol";

export interface MockNode {
  handle: NodeHandle;
  kind: NodeKind;
  parent: MockNode | null;
  children: MockNode[];
  styles: Map<string, StyleValue>;
  text?: string;
  image?: AssetHandle;
  ops?: ReadonlyArray<DrawOp>;
  box: Box;
  visible: boolean;
}

export class MockHost implements Host {
  private nextId = 1n;
  private readonly nodes = new Map<NodeHandle, MockNode>();
  private readonly frameCbs = new Set<(s: FrameSignal, t: number) => void>();
  private readonly listeners = new Map<string, Set<(p: unknown) => void>>();
  private readonly visibilityCbs = new Map<NodeHandle, Set<(v: boolean) => void>>();
  private readonly invokeStubs = new Map<string, (payload: unknown) => Promise<unknown>>();
  private clock = 0;

  // --- introspection (test-only) -----------------------------------------
  get root(): MockNode | undefined {
    for (const n of this.nodes.values()) if (n.parent === null) return n;
    return undefined;
  }
  node(h: NodeHandle): MockNode {
    const n = this.nodes.get(h);
    if (!n) throw new Error(`MockHost: unknown handle ${h}`);
    return n;
  }
  emit<T>(channel: string, payload: T): void {
    const set = this.listeners.get(channel);
    if (set) for (const cb of set) cb(payload);
  }
  setInvokeStub(command: string, handler: (payload: unknown) => Promise<unknown>): void {
    this.invokeStubs.set(command, handler);
  }
  /** Drive one frame manually. Tests use this instead of waiting for vsync. */
  fireFrame(signal: FrameSignal = "tick"): void {
    this.clock += 16;
    for (const cb of this.frameCbs) cb(signal, this.clock);
  }
  setBox(handle: NodeHandle, box: Box): void {
    this.node(handle).box = box;
  }
  setVisible(handle: NodeHandle, visible: boolean): void {
    const n = this.node(handle);
    if (n.visible === visible) return;
    n.visible = visible;
    const cbs = this.visibilityCbs.get(handle);
    if (cbs) for (const cb of cbs) cb(visible);
  }

  // --- Host impl ----------------------------------------------------------
  createNode(kind: NodeKind): NodeHandle {
    const handle = asNodeHandle(this.nextId++);
    this.nodes.set(handle, {
      handle,
      kind,
      parent: null,
      children: [],
      styles: new Map(),
      box: { x: 0, y: 0, w: 0, h: 0 },
      visible: true,
    });
    return handle;
  }
  destroyNode(handle: NodeHandle): void {
    const n = this.nodes.get(handle);
    if (!n) return;
    if (n.parent) {
      const i = n.parent.children.indexOf(n);
      if (i >= 0) n.parent.children.splice(i, 1);
    }
    // Recursively destroy children to mirror engine behaviour.
    for (const c of [...n.children]) this.destroyNode(c.handle);
    this.nodes.delete(handle);
    this.visibilityCbs.delete(handle);
  }
  appendChild(parent: NodeHandle, child: NodeHandle): void {
    const p = this.node(parent), c = this.node(child);
    if (c.parent) {
      const i = c.parent.children.indexOf(c);
      if (i >= 0) c.parent.children.splice(i, 1);
    }
    c.parent = p;
    p.children.push(c);
  }
  insertBefore(parent: NodeHandle, child: NodeHandle, before: NodeHandle): void {
    const p = this.node(parent), c = this.node(child), b = this.node(before);
    if (c.parent) {
      const i = c.parent.children.indexOf(c);
      if (i >= 0) c.parent.children.splice(i, 1);
    }
    const idx = p.children.indexOf(b);
    c.parent = p;
    p.children.splice(idx < 0 ? p.children.length : idx, 0, c);
  }
  removeChild(parent: NodeHandle, child: NodeHandle): void {
    const p = this.node(parent), c = this.node(child);
    const i = p.children.indexOf(c);
    if (i >= 0) p.children.splice(i, 1);
    c.parent = null;
  }
  setStyle(handle: NodeHandle, key: string, value: StyleValue): void {
    this.node(handle).styles.set(key, value);
  }
  setText(handle: NodeHandle, content: string): void {
    this.node(handle).text = content;
  }
  setImageSrc(handle: NodeHandle, asset: AssetHandle): void {
    this.node(handle).image = asset;
  }
  setDrawOps(handle: NodeHandle, ops: ReadonlyArray<DrawOp>): void {
    this.node(handle).ops = ops;
  }
  measure(handle: NodeHandle): Box {
    return this.node(handle).box;
  }
  onFrame(cb: (signal: FrameSignal, t: number) => void): HostSubscription {
    this.frameCbs.add(cb);
    return { unsubscribe: () => this.frameCbs.delete(cb) };
  }
  requestLayout(): void {
    // In the mock, layout is a no-op; tests can fire `post-layout` manually.
  }
  requestPaint(): void {}
  listen<T>(channel: string, cb: (payload: T) => void): HostSubscription {
    let set = this.listeners.get(channel);
    if (!set) this.listeners.set(channel, (set = new Set()));
    set.add(cb as (p: unknown) => void);
    return { unsubscribe: () => set!.delete(cb as (p: unknown) => void) };
  }
  invoke<T>(command: string, payload: unknown): Promise<T> {
    const stub = this.invokeStubs.get(command);
    if (!stub) return Promise.reject(new Error(`MockHost: no stub for ${command}`));
    return stub(payload) as Promise<T>;
  }
  onVisibility(handle: NodeHandle, cb: (v: boolean) => void): HostSubscription {
    let set = this.visibilityCbs.get(handle);
    if (!set) this.visibilityCbs.set(handle, (set = new Set()));
    set.add(cb);
    return { unsubscribe: () => set!.delete(cb) };
  }
  log(level: string, msg: string): void {
    void level;
    void msg;
  }
}
