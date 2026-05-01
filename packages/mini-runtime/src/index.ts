// carbon-mini-runtime — Solid universal renderer wired into the carbon-mini
// scene-graph host imports. Configured to be the `moduleName` for
// vite-plugin-solid's universal preset:
//
//   solid({ solid: { generate: 'universal', moduleName: 'carbon-mini-runtime' } })
//
// The plugin then emits JSX as calls to the renderer functions exported here.

import { createRenderer } from "solid-js/universal";
import { createEffect, createSignal } from "solid-js";

// ─── Host imports declared by runtimes/mini/src/main.rs ──────────────────
// These are bound globals exposed by the runtime; no DOM, no IPC envelope.
declare const __cm_create_node: (id: number, tag: string, propsJson: string) => void;
declare const __cm_set_text: (id: number, text: string) => void;
declare const __cm_set_prop: (id: number, key: string, valueJson: string) => void;
declare const __cm_insert_node: (parentId: number, childId: number, beforeId: number) => void;
declare const __cm_remove_node: (id: number) => void;
declare const __cm_set_root: (id: number) => void;
declare const __cm_request_paint: () => void;
// GPU canvas host imports — bound by the runtime in main.rs::register_host_imports.
// Lazy: the wgpu device is constructed on the FIRST __carbon_canvas_create
// call. UI-only apps never trigger GPU init.
declare const __carbon_canvas_create: (width: number, height: number) => number;
declare const __carbon_canvas_resize: (id: number, width: number, height: number) => void;
declare const __carbon_canvas_clear: (id: number, r: number, g: number, b: number, a: number) => void;
declare const __carbon_canvas_destroy: (id: number) => void;

// ─── Scene node — the unit Solid mutates ─────────────────────────────────
export interface CmNode {
  id: number;
  tag: string;
  parent: CmNode | null;
  children: CmNode[];
  isText: boolean;
  /** Set on `<canvas>` intrinsics. Lazily initialized when width+height
   *  arrive on the node — that's when we ask Rust to create a wgpu
   *  surface. Stored back into props so the rasterizer can find it. */
  canvasId?: number;
  /** Last applied canvas pixel size. Tracked so we can call resize
   *  instead of recreating when only one of {width, height} changes. */
  canvasW?: number;
  canvasH?: number;
}

let nextId = 100;
const clickHandlers = new Map<number, (e: ClickEvent) => void>();
const nodeTexts = new Map<number, string>();

export interface ClickEvent {
  id: number;
}

// Exposed to Rust hit-testing path: when a node is clicked, the runtime
// evaluates `globalThis.__cm_dispatch_click(<node-id>)`, which lands here.
(globalThis as any).__cm_dispatch_click = (id: number) => {
  const handler = clickHandlers.get(id);
  if (handler) {
    handler({ id });
    __cm_request_paint();
  }
};

function freshNode(tag: string, isText = false): CmNode {
  const id = nextId++;
  __cm_create_node(id, tag, "{}");
  return { id, tag, parent: null, children: [], isText };
}

// ─── Canvas intrinsic plumbing ────────────────────────────────────────────
//
// The <canvas> intrinsic creates a Rust-side wgpu surface lazily — only
// when both width AND height are known on the JS-side node. That keeps
// the lazy-init contract: a UI-only app that never instantiates a
// <canvas> never triggers wgpu device construction.
//
// onReady gets called once per surface lifetime with `{ id }`. Phase 1
// callers issue draw commands by passing this id to
// __carbon_canvas_clear etc. directly. Phase 2's three.js renderer will
// instead consume the id internally.
const canvasReadyHandlers = new Map<number, (info: { id: number }) => void>();

function ensureCanvasSurface(node: CmNode) {
  // Need a real width AND height before we can ask wgpu for a texture.
  if (node.canvasW == null || node.canvasH == null) return;
  if (node.canvasId != null) return;
  const id = __carbon_canvas_create(node.canvasW, node.canvasH);
  if (!id || id <= 0) return; // GPU init failed; node stays inert.
  node.canvasId = id;
  // Persist the id on the scene node so the rasterizer can find the
  // matching wgpu surface during paint.
  __cm_set_prop(node.id, "canvas_id", String(id));
  const onReady = canvasReadyHandlers.get(node.id);
  if (onReady) onReady({ id });
}

// ─── Renderer: maps Solid's universal API onto our scene-graph host imports
const renderer = createRenderer<CmNode>({
  createElement(tag: string): CmNode {
    return freshNode(tag);
  },
  createTextNode(value: string): CmNode {
    const n = freshNode("text", true);
    const strValue = String(value);
    __cm_set_text(n.id, strValue);
    nodeTexts.set(n.id, strValue);
    return n;
  },
  replaceText(textNode: CmNode, value: string) {
    const strValue = String(value);
    __cm_set_text(textNode.id, strValue);
    nodeTexts.set(textNode.id, strValue);
    __cm_request_paint();
  },
  setProperty(node: CmNode, name: string, value: any) {
    // ── Canvas-specific props ──────────────────────────────────────
    // These intercepts fire for <canvas> nodes only; for everything
    // else they fall through to the generic setProperty path below.
    if (node.tag === "canvas") {
      if (name === "width" || name === "height") {
        const n = typeof value === "number" ? value : Number(value);
        if (Number.isFinite(n) && n > 0) {
          if (name === "width") node.canvasW = Math.round(n);
          else node.canvasH = Math.round(n);
          if (node.canvasId == null) {
            ensureCanvasSurface(node);
          } else if (node.canvasW != null && node.canvasH != null) {
            __carbon_canvas_resize(node.canvasId, node.canvasW, node.canvasH);
          }
          // Forward width/height to the scene node so taffy lays out the box.
          __cm_set_prop(node.id, name, String(name === "width" ? node.canvasW : node.canvasH));
          __cm_request_paint();
        }
        return;
      }
      // onReady({ id }): runs once when the wgpu surface is created.
      // The user uses `id` to call __carbon_canvas_clear etc. directly.
      if (name === "onReady") {
        if (typeof value === "function") {
          canvasReadyHandlers.set(node.id, value as any);
          // If the surface was already created (props came in a different
          // order), fire immediately.
          if (node.canvasId != null) {
            try { (value as any)({ id: node.canvasId }); } catch {}
          }
        } else {
          canvasReadyHandlers.delete(node.id);
        }
        return;
      }
      // ref={(el) => ...} — pass the CmNode (with `canvasId` set, if
      // available). Solid will call this synchronously during render.
      if (name === "ref") {
        if (typeof value === "function") {
          try { value(node); } catch {}
        }
        return;
      }
    }

    // Style: spread each rule as a separate scene prop.
    if (name === "style" && value && typeof value === "object") {
      for (const key of Object.keys(value)) {
        __cm_set_prop(node.id, key, JSON.stringify(value[key]));
      }
      __cm_request_paint();
      return;
    }
    // Click: register handler + mark node clickable for hit-testing.
    if (name === "onClick" || name === "onclick") {
      if (typeof value === "function") {
        clickHandlers.set(node.id, value);
        __cm_set_prop(node.id, "clickable", "true");
      } else {
        clickHandlers.delete(node.id);
        __cm_set_prop(node.id, "clickable", "false");
      }
      return;
    }
    // class — Tailwind plugin compiles to inline style; if a raw class string
    // arrives at runtime we just stash it as a prop for now (future: lookup
    // table). Doesn't crash; just won't visually apply.
    if (name === "class" || name === "className") {
      __cm_set_prop(node.id, "className", JSON.stringify(value));
      return;
    }
    // Generic: stringify the value and forward.
    __cm_set_prop(node.id, name, JSON.stringify(value));
    __cm_request_paint();
  },
  insertNode(parent: CmNode, node: CmNode, anchor?: CmNode) {
    if (node.parent) {
      const i = node.parent.children.indexOf(node);
      if (i >= 0) node.parent.children.splice(i, 1);
    }
    node.parent = parent;
    if (anchor) {
      const i = parent.children.indexOf(anchor);
      parent.children.splice(i < 0 ? parent.children.length : i, 0, node);
      __cm_insert_node(parent.id, node.id, anchor.id);
    } else {
      parent.children.push(node);
      __cm_insert_node(parent.id, node.id, -1);
    }
    __cm_request_paint();
  },
  isTextNode(node: CmNode): boolean {
    return node.isText;
  },
  removeNode(parent: CmNode, node: CmNode) {
    const i = parent.children.indexOf(node);
    if (i >= 0) parent.children.splice(i, 1);
    node.parent = null;
    // Tear down the wgpu surface if this was a <canvas> intrinsic.
    if (node.tag === "canvas" && node.canvasId != null) {
      __carbon_canvas_destroy(node.canvasId);
      node.canvasId = undefined;
    }
    canvasReadyHandlers.delete(node.id);
    __cm_remove_node(node.id);
    __cm_request_paint();
  },
  getParentNode(node: CmNode): CmNode | undefined {
    return node.parent ?? undefined;
  },
  getFirstChild(node: CmNode): CmNode | undefined {
    return node.children[0];
  },
  getNextSibling(node: CmNode): CmNode | undefined {
    if (!node.parent) return undefined;
    const i = node.parent.children.indexOf(node);
    return node.parent.children[i + 1];
  },
});

// ─── Public API: vite-plugin-solid emits JSX as calls to these names ─────
// Re-exporting from the renderer object — same identities Solid's compiler expects.
// (Solid's universal renderer exports `setProp`, not `setProperty`. We pass our
// `setProperty` config option to createRenderer; the renderer wraps it as `setProp`.)
export const {
  render,
  effect,
  memo,
  createComponent,
  createElement,
  createTextNode,
  insertNode,
  insert,
  spread,
  setProp,
  mergeProps,
  use,
} = renderer as any;

// ─── Convenience: mount a component into the runtime's pre-allocated root ─
// The runtime creates a root node with id=1 lazily on first __cm_set_root call.
const ROOT_ID = 1;
let rootNode: CmNode | null = null;

function getRoot(): CmNode {
  if (!rootNode) {
    __cm_create_node(ROOT_ID, "view", "{}");
    __cm_set_root(ROOT_ID);
    rootNode = { id: ROOT_ID, tag: "view", parent: null, children: [], isText: false };
  }
  return rootNode;
}

// Tracks Solid's dispose handle for the most recent mount. Used by HMR
// teardown so reloads dispose the previous owner tree (and its effects)
// before constructing a new one.
let lastDispose: (() => void) | null = null;

/** Mount a component as the root of the scene graph. */
export function mount(component: () => any): void {
  // Track the dispose handle returned by Solid's render() so HMR reloads
  // can tear down the previous reactive owner tree before mounting the
  // new one. Without this, signals from the old component graph keep
  // their effects alive — when the new bundle re-creates them under
  // (presumably) different node IDs, the stale effects fire against
  // dead scene nodes and we get phantom paints / leaks.
  if (lastDispose) {
    try { lastDispose(); } catch {}
    lastDispose = null;
  }
  lastDispose = render(component, getRoot());
  __cm_request_paint();
}

// ─── HMR support ─────────────────────────────────────────────────────────
// The Rust runtime calls globalThis.__cm_hmr_reset() before re-eval'ing
// a new bundle. We tear down all module-level state that depends on
// scene-node identity (root, click handlers, ID counter) so the next
// mount() builds a clean tree. The __hmr_state Map is intentionally NOT
// cleared — that's where createPersistentSignal stashes signal values
// across reloads. The whole point of this is to survive there.
(globalThis as any).__cm_hmr_reset = () => {
  if (lastDispose) {
    try { lastDispose(); } catch {}
    lastDispose = null;
  }
  rootNode = null;
  clickHandlers.clear();
  canvasReadyHandlers.clear();
  nodeTexts.clear();
  // Note: we don't enumerate-and-destroy live canvas surfaces here. The
  // Rust-side scene reset_for_hmr() drops the scene-graph references to
  // them, but the wgpu surfaces themselves stay in gpu::registry until
  // the new bundle's <canvas> intrinsics replace them. This is fine for
  // dev: the leak is bounded and bytecount-tiny per surface. A full
  // sweep would cost more than it gains.
  // Don't reset nextId — IDs are node identifiers, and keeping them
  // monotonic avoids any chance of collision with stale references.
  // (The Rust scene is wiped fully via reset_for_hmr() before we land here.)
};

/**
 * Like Solid's `createSignal`, but the value is stashed in a global
 * `__hmr_state` Map keyed by `key` and restored across `--dev` HMR
 * reloads. Because the Rust runtime keeps the rquickjs context alive
 * across re-eval, this Map literally survives in the same JS heap —
 * so the new component's first read sees the previous value with no
 * disk hop, no serialization, no flash-of-stale state.
 *
 * Usage:
 *   const [count, setCount] = createPersistentSignal("counter.count", 0);
 *
 * Limitations (v1):
 *   - User must supply a stable key per signal. Future v2 lifts this
 *     via a Babel transform that auto-keys every createSignal call by
 *     (file, function name, signal-call index).
 *   - Stash values must be structurally cloneable — for v1 the only
 *     real constraint is "no functions, no scene-node refs". Numbers,
 *     strings, plain objects, and arrays all work.
 */
export function createPersistentSignal<T>(key: string, initial: T) {
  const stash: Map<string, unknown> =
    ((globalThis as any).__hmr_state ??= new Map());
  const restored = stash.has(key) ? (stash.get(key) as T) : initial;
  const [value, setValue] = createSignal<T>(restored);
  // Mirror every set into the stash. createEffect runs eagerly once,
  // so the initial value lands in the stash on first mount too — that
  // way the first reload-after-startup also restores cleanly even if
  // the user never called setValue.
  createEffect(() => {
    stash.set(key, value());
  });
  return [value, setValue] as const;
}

// Also export createEffect + createSignal from solid-js for convenience.
// Apps re-export from here so users have a single import.
export { createEffect, createSignal };

// Polyfills (performance, setTimeout, process, crypto stub) live in
// polyfills.ts. Apps that use NPM packages should `import
// "carbon-mini-runtime/polyfills"` as their FIRST import so the polyfills
// run before package module-init code touches them.

// ─── Testing API: AI-navigable scene inspection ──────────────────────────
// Install __cm_test global with methods to query, navigate, and inspect
// the rendered scene tree. Used by automated tests and AI agents.
interface TestNode {
  id: number;
  tag: string;
  text?: string;
  children: TestNode[];
}

function serializeNodeTree(node: CmNode): TestNode {
  return {
    id: node.id,
    tag: node.tag,
    text: nodeTexts.get(node.id),
    children: node.children.map(serializeNodeTree),
  };
}

function findNodesByText(node: CmNode | null, text: string, results: TestNode[] = []): TestNode[] {
  if (!node) return results;
  const nodeText = nodeTexts.get(node.id);
  if (nodeText === text) {
    results.push(serializeNodeTree(node));
  }
  node.children.forEach(child => findNodesByText(child, text, results));
  return results;
}

function findNodesByTag(node: CmNode | null, tag: string, results: TestNode[] = []): TestNode[] {
  if (!node) return results;
  if (node.tag === tag) {
    results.push(serializeNodeTree(node));
  }
  node.children.forEach(child => findNodesByTag(child, tag, results));
  return results;
}

// Walk up parent chain to find the nearest clickable ancestor (text nodes
// don't carry click handlers — their parent view does).
function findClickableAncestor(startId: number): number | null {
  // Walk the live CmNode tree (not the serialized one) to follow .parent.
  function walk(n: CmNode | null): CmNode | null {
    if (!n) return null;
    if (clickHandlers.has(n.id)) return n;
    return null;
  }
  // Find the live node by id, then walk up.
  function findLive(node: CmNode | null, id: number): CmNode | null {
    if (!node) return null;
    if (node.id === id) return node;
    for (const c of node.children) {
      const f = findLive(c, id);
      if (f) return f;
    }
    return null;
  }
  let cur = findLive(rootNode, startId);
  while (cur) {
    if (clickHandlers.has(cur.id)) return cur.id;
    cur = cur.parent;
  }
  return null;
}

(globalThis as any).__cm_test = {
  findByText(text: string): TestNode[] {
    return findNodesByText(rootNode, text);
  },

  findByTag(tag: string): TestNode[] {
    return findNodesByTag(rootNode, tag);
  },

  dump(): string {
    return JSON.stringify(rootNode ? serializeNodeTree(rootNode) : null);
  },

  clickId(id: number): void {
    // If the node itself isn't clickable, walk up to find a clickable
    // ancestor — matches what the runtime's hit-test would find.
    const target = clickHandlers.has(id) ? id : findClickableAncestor(id);
    if (target != null) {
      (globalThis as any).__cm_dispatch_click?.(target);
      __cm_request_paint();
    }
  },

  clickText(text: string): void {
    const nodes = findNodesByText(rootNode, text);
    if (nodes.length > 0) {
      this.clickId(nodes[0].id);
    }
  },

  signals(): Record<string, unknown> {
    const stash = (globalThis as any).__hmr_state;
    if (!stash) return {};
    return Object.fromEntries(stash);
  },

  triggerPaint(): void {
    __cm_request_paint();
  },
};
