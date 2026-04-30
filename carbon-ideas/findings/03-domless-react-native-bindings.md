# Carbon — DOM-less React (and Vue/Svelte/Preact/Lit) on a Native Scene Graph

> Architectural survey and recommendation for running web-native UI frameworks on top of a single-runtime, no-IPC, Skia + Taffy + Stylo + AccessKit stack — extending what Solid already does for us to the rest of the ecosystem.

---

## 0. The problem in one paragraph

Solid works in our runtime today because Solid's reactivity is fine-grained and **does not go through a virtual DOM at all** — it just calls `insertNode`, `setAttribute`, etc. on whatever "universal" target you give it. So we wrote a target that maps those calls onto Skia draw nodes. Job done for Solid.

React, Vue, Svelte, Preact and Lit are **not** so polite. They assume:

1. A `document` global with `createElement`, `createTextNode`, `addEventListener`.
2. An `Element` prototype chain with `parentNode`, `childNodes`, `style`, `classList`, `getBoundingClientRect`.
3. A `window` with `requestAnimationFrame`, `MutationObserver`, `ResizeObserver`.
4. A real CSSOM and event loop.

We need a story for each that lets a user app's source code run **unmodified** on top of our Rust core (winit + Skia + Taffy + Stylo + AccessKit), inside a single JS engine embedded in-process — no Chromium, no Node child, no JSON-over-pipe bridge.

The good news: this has been done four times in production already (React Native, NodeGUI, Lynx, Hippy/Kraken). The bad news: each one paid a different tax. This document picks the tax we want to pay.

---

## 1. The "Host Config" approach: `react-reconciler`

`react-reconciler` is the under-the-hood package React itself uses to drive `react-dom`, `react-native`, `react-three-fiber`, `react-pdf`, `react-ink`, `ink`, `react-figma`, `react-nodegui`. You give it an object — the **host config** — that tells React how to materialise instances on your platform. React keeps diffing, hooks, suspense and concurrent rendering for itself; you only implement the imperative bridge.

### 1.1 The host config interface (mutation mode)

The interface lives in `react-reconciler/src/ReactFiberHostConfig.js`. Methods you must provide:

```ts
type HostConfig = {
  // identity
  getRootHostContext(rootContainer): HostContext;
  getChildHostContext(parentCtx, type, root): HostContext;

  // creation
  createInstance(type, props, root, hostCtx, internalHandle): Instance;
  createTextInstance(text, root, hostCtx, internalHandle): TextInstance;

  // initial mount
  appendInitialChild(parent, child): void;
  finalizeInitialChildren(instance, type, props, root, hostCtx): boolean;

  // scheduling
  scheduleMicrotask(fn): void;
  scheduleTimeout(fn, ms): TimeoutHandle;
  cancelTimeout(handle): void;
  noTimeout: -1;

  // commit (mutation mode)
  supportsMutation: true;
  appendChild(parent, child): void;
  appendChildToContainer(container, child): void;
  insertBefore(parent, child, before): void;
  insertInContainerBefore(container, child, before): void;
  removeChild(parent, child): void;
  removeChildFromContainer(container, child): void;
  prepareUpdate(instance, type, oldProps, newProps, root, hostCtx): UpdatePayload | null;
  commitUpdate(instance, payload, type, oldProps, newProps, internalHandle): void;
  commitTextUpdate(textInstance, oldText, newText): void;
  commitMount(instance, type, props, internalHandle): void;

  // hidden subtrees / Offscreen
  hideInstance(i): void;
  unhideInstance(i, props): void;
  hideTextInstance(t): void;
  unhideTextInstance(t, text): void;

  // misc
  shouldSetTextContent(type, props): boolean;
  resetTextContent(instance): void;
  clearContainer(container): void;
  preparePortalMount(container): void;
  getPublicInstance(instance): PublicInstance;
  prepareForCommit(container): Object | null;
  resetAfterCommit(container): void;
  getCurrentEventPriority(): EventPriority;
  detachDeletedInstance(node): void;
};
```

There is also a **persistent mode** (`supportsPersistence: true`, used by react-figma and react-pdf) where the renderer rebuilds an immutable tree each commit (`cloneInstance`, `createContainerChildSet`, `appendChildToContainerChildSet`, `finalizeContainerChildren`, `replaceContainerChildren`). For Skia we want mutation mode — it matches a mutable retained scene graph perfectly.

### 1.2 A minimal Skia host config skeleton

Everything `core.*` is a host function exposed by Rust to the JS engine — one FFI call, no JSON:

```ts
// carbon/host-config-react.ts
import Reconciler from 'react-reconciler';
import { DefaultEventPriority } from 'react-reconciler/constants';

declare const core: {
  createNode(kind: number): number;            // returns stable NodeId (u32)
  destroyNode(id: number): void;
  appendChild(parent: number, child: number): void;
  insertBefore(parent: number, child: number, before: number): void;
  removeChild(parent: number, child: number): void;
  setText(id: number, text: string): void;
  setProp(id: number, key: number, value: any): void; // key is interned u32
  setStyle(id: number, decl: number /*StyleHandle*/): void;
  intern(s: string): number;
};

const KIND = { View: 1, Text: 2, Image: 3, ScrollView: 4, TextInput: 5 } as const;

type Instance     = { id: number; type: string; props: Record<string, any> };
type TextInstance = { id: number; text: string };
type Container    = { id: number };
type UpdatePayload = Array<[number, any]>;

export const SkiaReconciler = Reconciler({
  supportsMutation: true,
  supportsPersistence: false,
  supportsHydration: false,

  getRootHostContext: () => ({}),
  getChildHostContext: (p) => p,
  getPublicInstance: (i) => i,
  prepareForCommit: () => null,
  resetAfterCommit: () => {},
  preparePortalMount: () => {},

  createInstance(type, props) {
    const kind = (KIND as any)[type] ?? KIND.View;
    const id = core.createNode(kind);
    for (const k in props) {
      if (k === 'children' || k === 'ref') continue;
      core.setProp(id, core.intern(k), props[k]);
    }
    return { id, type, props };
  },

  createTextInstance(text) {
    const id = core.createNode(KIND.Text);
    core.setText(id, text);
    return { id, text };
  },

  appendInitialChild: (p, c) => core.appendChild(p.id, c.id),
  finalizeInitialChildren: () => false,
  shouldSetTextContent: (_, p) =>
    typeof p.children === 'string' || typeof p.children === 'number',
  resetTextContent: (i) => core.setText(i.id, ''),
  clearContainer: () => {},

  appendChild: (p, c) => core.appendChild(p.id, c.id),
  appendChildToContainer: (c, child) => core.appendChild(c.id, child.id),
  insertBefore: (p, c, b) => core.insertBefore(p.id, c.id, b.id),
  insertInContainerBefore: (c, child, b) => core.insertBefore(c.id, child.id, b.id),
  removeChild: (p, c) => core.removeChild(p.id, c.id),
  removeChildFromContainer: (c, child) => core.removeChild(c.id, child.id),

  prepareUpdate(_inst, _type, oldProps, newProps): UpdatePayload | null {
    const diff: UpdatePayload = [];
    for (const k in newProps) {
      if (k === 'children' || k === 'ref') continue;
      if (!Object.is(oldProps[k], newProps[k]))
        diff.push([core.intern(k), newProps[k]]);
    }
    for (const k in oldProps) if (!(k in newProps))
      diff.push([core.intern(k), undefined]);
    return diff.length ? diff : null;
  },

  commitUpdate(instance, payload) {
    for (const [k, v] of payload) core.setProp(instance.id, k, v);
  },
  commitTextUpdate: (t, _o, n) => core.setText(t.id, n),
  commitMount: () => {},

  hideInstance:   (i)    => core.setProp(i.id, core.intern('display'), 'none'),
  unhideInstance: (i, p) => core.setProp(i.id, core.intern('display'), p.display ?? 'flex'),
  hideTextInstance:   (t)       => core.setText(t.id, ''),
  unhideTextInstance: (t, text) => core.setText(t.id, text),

  detachDeletedInstance: (n) => core.destroyNode(n.id),

  scheduleMicrotask: queueMicrotask,
  scheduleTimeout: setTimeout,
  cancelTimeout: clearTimeout,
  noTimeout: -1,
  getCurrentEventPriority: () => DefaultEventPriority,
});

export function render(element: any, container: Container) {
  const root = SkiaReconciler.createContainer(container, 0, null, false, false, '', () => {}, null);
  SkiaReconciler.updateContainer(element, root, null, null);
}
```

That is it — about 150 lines and React works. **No `document`, no DOM.** Same shape as react-three-fiber (~1k loc), react-nodegui, react-pdf.

### 1.3 Why this is the best primary path for React

- React itself is not part of the deal. Pull in `react` and `react-reconciler`, both vanilla npm with no browser dependencies.
- Concurrent rendering, transitions, Suspense, error boundaries, refs — *all already work* through the reconciler.
- Component code does not call `document` directly; only `react-dom` did, and we replaced it.
- The exception is third-party libraries that touch `document.body`, `MutationObserver` etc. Those go through section 3's DOM shim — secondary, not primary.

---

## 2. Faking a DOM with jsdom / happy-dom / linkedom

|  | jsdom | happy-dom | linkedom |
|---|---|---|---|
| Spec coverage | ~85% HTML5 | ~70% | ~50% (DOM core only) |
| Performance | slow (parse5, vm contexts) | 3–5× faster | 10× faster |
| Bundle size | 3 MB+ | ~600 KB | ~80 KB |
| Layout / CSS | none | none | none |
| Use in carbon | no | edge case | optional fallback |

The honest verdict: **none of these draws pixels.** They give you a tree of JS objects. You would still walk that tree on every commit and translate to scene-graph ops — exactly what the reconciler approach already does, except the reconciler does it incrementally with diffing.

Where they earn their keep: SSR, `dangerouslySetInnerHTML`, HTML-string ingestion (charts emitting SVG), test fixtures. Keep linkedom as an *opt-in* fallback module loaded only when an app uses `innerHTML`. Default app: no jsdom.

---

## 3. The DOM shim: a JS façade backed by host objects

Implement *the surface area of the DOM that frameworks actually touch* — perhaps 200 methods and properties — as thin JS classes whose internal state is a stable handle to a Rust scene-graph node.

### 3.1 Lynx (ByteDance, OSS March 2025)

Headline differentiators vs React Native:

- **PrimJS** — fork of QuickJS-NG with bytecode caching, hidden-class shapes, inline caches. Hermes-class perf, QuickJS-class footprint (~600 KB).
- **Dual-thread model.** Two JS contexts in-process: a *Main Thread Script* (MTS) for hot-path UI code and a *Background Thread Script* (BTS) for the user's framework. They share element handles, not messages.
- **Element PAPI.** A C/C++ API exposing element creation, attribute set, event subscription. JS binds to it via PrimJS host objects. **No DOM in the JS side by default**; the element tree lives in C++ and JS sees handles.
- **CSS done natively** in C++; selectors compiled at build time.
- **Layout engine.** Yoga-derived flexbox plus their own grid, in C++.
- **ReactLynx.** A React-flavoured framework whose reconciler targets the element PAPI.

Lesson: **the JS DOM shim is optional; a Rust-side scene graph plus a PAPI is enough**, provided every framework adapter targets the PAPI directly.

### 3.2 Kraken (Alibaba, archived 2022, rebooted as WebF)

Opposite extreme: a *full* W3C DOM and CSSOM in C++/Dart on top of Flutter. JS engine was QuickJS. Every `document.createElement('div')` returned a JS wrapper around a C++ `Element` whose render-object was a Flutter `RenderBox`.

Cost: implementing 80% of the DOM took years and they still did not match Chromium. Benefit: most React/Vue apps ran with no source changes, including ones using `innerHTML` and `.style.transform`.

Lesson: **don't try to implement 80% of the DOM**. Implement the 20% the major frameworks emit when targeting the renderer interfaces in §1 and §4; document the rest as "polyfill if your app needs it."

### 3.3 Hippy (Tencent)

The cleanest layered study:

```
   user JS (React / Vue)
   ─────────────────────
   @hippy/react  |  @hippy/vue          (renderers)
   ─────────────────────
   Hippy DOM (JS)         <- minimal Element/Node, ~3k loc
   ─────────────────────
   Hippy C++ DOM Manager  <- holds the scene graph
   ─────────────────────
   Native renderer (TDF) + Layout (Yoga / Taitank)
```

`@hippy/react` is a `react-reconciler` host config; `@hippy/vue` is a `createRenderer`. The Hippy DOM JS layer is exactly the shim we want: small, deliberately incomplete, every operation forwards to C++ via a handle. It exists *only* for third-party libs.

Steal Hippy's **driver pattern** (multiple framework adapters share one DOM-manager).

### 3.4 NodeGUI / react-nodegui

Qt under Node. `react-nodegui` is a host config (~800 lines). No DOM shim — they accept that you write `<View>`/`<Text>`/`<Button>`, not `<div>`. Many users will accept this for performance.

### 3.5 Distilled architecture

```
                ┌──────────────────────────────────────┐
                │  app code (React / Vue / Svelte / …) │
                └───────────────┬──────────────────────┘
                                │
        ┌───────────────────────┼────────────────────────┐
        │                       │                        │
   reconciler              createRenderer          svelte $$render
   host-config             (Vue 3 RFC)             (target shim)
        │                       │                        │
        └───────────────────────┼────────────────────────┘
                                │
                          DOM shim (opt)
                                │
                       Element PAPI (host fns)
                                │
                ════════════════╪════════════════
                                │
                 ┌──────────────┴──────────────┐
                 │  Rust scene graph (Layer B) │
                 │  Skia + Taffy + Stylo       │
                 └─────────────────────────────┘
```

---

## 4. Other frameworks: same trick, framework by framework

### 4.1 Vue 3 — `createRenderer` from `@vue/runtime-core`

Vue's reconciler is fully extracted. The `RendererOptions` is morally identical to React's host config:

```ts
import { createRenderer } from '@vue/runtime-core';

const { createApp } = createRenderer<NodeId, NodeId>({
  createElement(type)             { return core.createNode(KIND[type] ?? KIND.View); },
  createText(text)                { const id = core.createNode(KIND.Text); core.setText(id, text); return id; },
  createComment()                 { return core.createNode(KIND.Comment); },
  setText(node, text)             { core.setText(node, text); },
  setElementText(node, text)      { core.setText(node, text); },
  patchProp(node, key, _prev, next) { core.setProp(node, core.intern(key), next); },
  insert(child, parent, anchor)   { anchor ? core.insertBefore(parent, child, anchor) : core.appendChild(parent, child); },
  remove(child)                   { core.destroyNode(child); },
  parentNode(node)                { return core.parentOf(node); },
  nextSibling(node)               { return core.nextSiblingOf(node); },
  querySelector()                 { return null; },
});
```

That is essentially the entire Vue adapter. Templates compile to `h()` calls hitting this interface.

### 4.2 Svelte — intercept the compile target

Svelte does not have a renderer abstraction; the compiler emits literal `document.createElement('div')` strings. Two viable strategies:

1. **Custom compiler target.** Svelte 5's runes-based runtime has a smaller surface. Fork `svelte/internal/client` and rewrite ~30 functions (`element`, `text`, `attr`, `set_attribute`, `append`, `insert`, `remove`, `listen`) to call `core.*` instead of `document.*`. This is what Svelte Native and svelte-gtk do.
2. **DOM shim path.** Provide enough of `document` and `Element` that Svelte's emitted code runs. Cheaper to implement, slower to execute.

Recommendation: ship (1) as `carbon-svelte` for performance; (2) is a fallback via the global shim.

### 4.3 Preact — `options.vnode` plus tiny DOM shim

Preact centralizes DOM interaction in `src/diff/index.js` and `src/diff/props.js`: `document.createElement`, `appendChild`, `removeChild`, `addEventListener`, direct `style.*` and `className` writes. About 40 distinct call sites.

`options.vnode`/`diffed`/`_commit` lets you intercept much, but not `document.createElement` itself. Preact is small enough that a 500-line `Element`/`Node`/`document` shim covers it completely.

Recommendation: DOM shim (cheap, 100% compatible).

### 4.4 Angular — `Renderer2`

Provide a custom `RendererFactory2` and bind. NativeScript does this. ~2k loc adapter, plus disable `platform-browser` for a custom platform.

### 4.5 Lit / Web Components — the hard case

Lit's `LitElement` extends `HTMLElement`, uses Shadow DOM via `attachShadow`, parses `html\`...\`` into a real DocumentFragment via `<template>`.

Required: `HTMLElement`, `customElements.define/get`, `ShadowRoot`, `attachShadow`, `<template>` cloning (`importNode(content, true)`), `MutationObserver` (for slot reprojection). Roughly 2000 lines of shim and the *layout* implications of slot reprojection are nontrivial.

Recommendation: declare Lit "tier 2" — works through the shim with documented limits.

### 4.6 SolidJS — already done, generalizing it

Solid uses `solid-js/universal` `createRenderer({createElement, createTextNode, isTextNode, replaceText, insertNode, removeNode, setProperty, getParentNode, getFirstChild, getNextSibling})` — nine functions. Existence proof for the entire architecture.

---

## 5. Single-runtime, no-IPC engine choice

This is where carbon diverges from React Native. RN's old architecture had a JSON bridge; the new architecture has JSI but still uses a separate JS thread with shared atomics. Lynx has dual JS contexts. We want **one process, one JS engine, direct host objects, synchronous calls**.

| Engine | Footprint | Perf | License | Embedding | Notes |
|---|---|---|---|---|---|
| **V8** | ~10 MB | best | BSD | hard (rusty_v8) | overkill, big binary, slow cold start |
| **Hermes** | ~1.5 MB | good w/ AOT bytecode | MIT | C++ API; `hermes-rs` exists but young | built for RN; AOT compile is huge |
| **QuickJS-NG / PrimJS** | ~600 KB | decent (PrimJS ICs push higher) | MIT | `rquickjs` excellent | small, easy embedding, clean FFI |
| **Boa** | pure Rust | slow (still) | MIT | native | no FFI cost; perf not yet there |
| **rquickjs** | wraps QuickJS | as QuickJS | MIT | best Rust ergonomics | **recommended default** |

**Recommendation: `rquickjs` as primary, with a feature-gated `hermes` backend for production builds where AOT-compiled bytecode matters.**

### 5.1 JSI-style host objects (no JSON)

```rust
// Rust side (rquickjs)
#[rquickjs::bind(object, public)]
mod core {
    pub fn create_node(kind: u32) -> u32 { scene::create(kind).0 }
    pub fn append_child(parent: u32, child: u32) {
        scene::append(NodeId(parent), NodeId(child));
    }
    pub fn set_prop(id: u32, key: u32, val: rquickjs::Value) {
        scene::set_prop(NodeId(id), InternedKey(key), val.into());
    }
}
```

```ts
// JS side
declare const core: {
  createNode(kind: number): number;
  appendChild(parent: number, child: number): void;
  setProp(id: number, key: number, val: any): void;
};
```

Each call is a single function invocation; arguments are SMI integers or interned string IDs. **No serialization, no marshalling, no async.** A scene-graph mutation is one JS function call plus one Rust fn call — ~50 ns.

Crucial design rule: **string keys are interned at module load** (`core.intern('backgroundColor') -> 17`) and the host config caches the integer. After warmup, no string flows across the boundary except text content.

---

## 6. Event system without a real DOM

### 6.1 Hit testing
Layout produces an axis-aligned bounding box per node plus a transform stack. On pointer event, Rust walks the scene graph from root, descending into children whose AABB contains the point, respecting `pointer-events`, `z-index` (stacking contexts), and clipping. Result: ordered list of nodes from leaf to root.

### 6.2 Synthetic event dispatch

```ts
class SyntheticEvent {
  type: string;
  target: ElementShim;
  currentTarget: ElementShim;
  bubbles = true;
  cancelable = true;
  defaultPrevented = false;
  propagationStopped = false;
  preventDefault()  { this.defaultPrevented = true; }
  stopPropagation() { this.propagationStopped = true; }
}
```

Rust dispatcher emits one host call: `js.dispatchEvent(targetId, eventDescriptor)`. JS-side, walk the parent chain (capture phase root→target, target, bubble phase target→root), invoking listeners registered via the shim's `addEventListener`. Use a `Map<NodeId, Map<EventType, Set<Handler>>>` *on the JS side*; do not round-trip through Rust per listener.

### 6.3 Pointer capture, focus, keyboard
- **Pointer capture:** `setPointerCapture(pointerId)` stores `(pointerId → NodeId)` on the Rust hit-test side; subsequent moves bypass hit testing.
- **Focus tree:** mirror DOM `tabindex`. Maintain a focusable nodes index in Rust, updated on `setProp(focusable=true)`. Tab/Shift-Tab walks DFS, positive tabindex first.
- **Keyboard:** winit `KeyEvent` → `KeyboardEvent` shim with `.key`, `.code`, `.metaKey`. Same dispatch path as pointer.

### 6.4 Not implemented
- Arbitrary `EventTarget` (non-Element). Skip.
- `composedPath()` past shadow boundaries. Document.
- `passive` listener heuristics — JS thread is the only thread; no-op.

---

## 7. Layout, style, and `getBoundingClientRect`

### 7.1 Layout: Taffy
Yoga + grid + block in Rust, MIT, used by Bevy and Blitz. Every scene-graph node carries a Taffy `NodeId`. On style change, mark dirty; on commit, run `compute_layout`.

### 7.2 Style: Stylo or hand-rolled subset
- **Stylo** (Servo). Full CSS3, matches Firefox. ~2 MB. Worth it for real `.css` files, `:hover`, media queries, animations.
- **Subset parser** (~500 lines): `display`, `flex-*`, `grid-*`, sizing, padding/margin, background, color, font, border, transform, opacity. No selectors beyond class, no cascade beyond inline + class. Adequate for 80% of apps; matches React Native's StyleSheet.

**Recommendation:** subset parser by default, Stylo behind `--features full-css`. Most React/Vue apps targeting our renderer will use CSS-in-JS (emotion, styled-components, vanilla-extract), which produces inline style objects. We do not need Stylo on the hot path.

### 7.3 `getBoundingClientRect`, `offsetWidth`, `scrollTop`

```ts
class ElementShim {
  getBoundingClientRect(): DOMRect {
    const r = core.getLayout(this._id);
    return { x: r.x, y: r.y, width: r.w, height: r.h, top: r.y, left: r.x,
             right: r.x + r.w, bottom: r.y + r.h, toJSON() { return this; } };
  }
  get offsetWidth()  { return core.getLayout(this._id).w; }
  get offsetHeight() { return core.getLayout(this._id).h; }
  get scrollTop()    { return core.getScroll(this._id).y; }
  set scrollTop(v)   { core.setScroll(this._id, undefined, v); }
}
```

If frameworks measure pre-paint, force layout sync via `core.flushLayout()` — same trick browsers use.

### 7.4 Observers
- **ResizeObserver** — implementable. Diff sizes per observed node on layout commit, push entries to a microtask-flushed queue.
- **IntersectionObserver** — implementable but expensive; piggyback on layout pass + scroll positions.
- **MutationObserver** — implement against shim mutations. Required for Lit and many third-party libs.

---

## 8. The portability claim — honest assessment

### Tier 1 (works unmodified, native-perf)
- React + react-reconciler (the headline)
- Vue 3 + createRenderer
- SolidJS (already done)
- Preact (with shim)
- Mithril, Inferno (with shim)
- React Native libs that use only `View`/`Text`/`Image` + Reanimated-style animation

### Tier 2 (works with caveats / opt-in modules)
- Svelte (custom compiler target or shim)
- Angular (Renderer2 adapter, ~2k loc)
- React libraries using `MutationObserver`/`ResizeObserver` (we polyfill)
- React libraries using simple `dangerouslySetInnerHTML` (linkedom on demand)
- Most `@radix-ui/*` primitives (focus, pointer capture, portals — we have all three)

### Tier 3 (hard, partial)
- Lit / native Web Components (Shadow DOM + `<template>` cloning)
- Anything depending on Chromium-exact pixel output (gradients, subpixel font hinting)
- Drag-and-drop API (`DataTransfer` is a behemoth)

### Tier 4 (effectively impossible)
- Eval-based template engines that build deep `innerHTML` trees (you would re-implement Servo)
- `document.execCommand` rich text (use a contenteditable polyfill or accept tier 4)
- WebGL / WebGPU drawn by app code (different problem; expose Skia canvas instead)
- iframes, browser history, navigation

This roughly matches the tiering Lynx, Kraken, Hippy and React Native arrived at independently. The 80/20 is real.

---

## 9. Recommended architecture for carbon

```
┌──────────────────────────────────────────────────────────────────────────┐
│ Layer F: USER APP CODE (unmodified React / Vue / Svelte / Solid app)     │
└──────────────────────────────────────────────────────────────────────────┘
                                     │
┌──────────────────────────────────────────────────────────────────────────┐
│ Layer E: FRAMEWORK ADAPTERS                                              │
│   carbon-react   = react-reconciler host config       (~500 loc)         │
│   carbon-vue     = @vue/runtime-core createRenderer   (~300 loc)         │
│   carbon-solid   = solid-js/universal renderer        (~150 loc) DONE    │
│   carbon-svelte  = patched svelte/internal/client     (~600 loc)         │
│   carbon-preact  = via DOM shim                                          │
│   carbon-lit     = Shadow DOM emulation               (tier 2)           │
└──────────────────────────────────────────────────────────────────────────┘
                                     │
┌──────────────────────────────────────────────────────────────────────────┐
│ Layer D: DOM SHIM (opt-in)                                               │
│   Element / Node / Document / Event / DOMRect                            │
│   ResizeObserver / MutationObserver / IntersectionObserver               │
│   ~1500 loc TS, every method forwards to host fns in Layer C             │
└──────────────────────────────────────────────────────────────────────────┘
                                     │     ▲
                              core.* host fns (sync)
                                     ▼     │
┌──────────────────────────────────────────────────────────────────────────┐
│ Layer C: EMBEDDED JS ENGINE (rquickjs default; hermes-rs feature flag)   │
│   - Single context, single thread (UI thread)                            │
│   - Host objects via JSI-style bindings                                  │
│   - Interned string keys                                                 │
│   - Microtask queue tied to winit event loop                             │
└──────────────────────────────────────────────────────────────────────────┘
                                     │
┌──────────────────────────────────────────────────────────────────────────┐
│ Layer B: SCENE GRAPH                                                     │
│   - Stable u32 NodeId arena (slotmap)                                    │
│   - Per-node: Kind, Style handle, Taffy NodeId, children Vec<NodeId>     │
│   - Mutation log for renderer & accessibility consumers                  │
│   - Hit-test acceleration (BVH/quadtree, optional)                       │
└──────────────────────────────────────────────────────────────────────────┘
                                     │
┌──────────────────────────────────────────────────────────────────────────┐
│ Layer A: RUST CORE                                                       │
│   winit (window + input)                                                 │
│   skia-safe / tiny-skia-software (paint)                                 │
│   Taffy (layout)                                                         │
│   Stylo or subset CSS parser                                             │
│   AccessKit (a11y tree pushed to OS)                                     │
│   cosmic-text (text shaping + bidi + emoji)                              │
└──────────────────────────────────────────────────────────────────────────┘
```

### 9.1 Threading model
One UI thread runs winit + scene graph + JS engine + Skia. Worker pool runs:
- Image decode (image / zune-jpeg)
- Network (reqwest async runtime, dispatched via `fetch`)
- Heavy text shaping for offscreen content
- (Optional) a second JS context for Lynx-style background work

Cross-thread: message channels with `Arc`-shared scene-graph snapshots; **no JSON, no string serialization** (Lynx, again).

### 9.2 Boot sequence
1. Rust `main()` opens a winit window, creates Skia surface.
2. Rust constructs scene-graph root (NodeId 0).
3. Rust spins up rquickjs `Runtime` + `Context`; binds `core.*`.
4. Rust loads the bundled JS app (`rust-embed` or filesystem).
5. JS app imports `carbon-react`, calls `render(<App/>, root)`.
6. Reconciler host config calls `core.createNode(...)` etc.
7. Event loop drives `requestAnimationFrame`, layout, paint.

### 9.3 Event loop
```
winit event ──► dispatch (Rust) ──► JS handler via host call
                       │
                       └► layout dirty mark
                                │
                       AnimationFrame tick:
                          1. JS rAF callbacks
                          2. flush JS microtasks
                          3. recompute styles for dirty subtrees
                          4. Taffy layout pass
                          5. fire ResizeObserver entries
                          6. Skia paint
                          7. AccessKit tree update
```
Matches the browser's "rendering steps" loop almost exactly.

---

## 10. Prior art bibliography (study in this order)

1. **`facebook/react` `packages/react-reconciler`** — read `ReactFiberHostConfig.js`, `ReactFiberCompleteWork.js`, `ReactFiberCommitWork.js`. Whole interface fits in a day.
2. **`pmndrs/react-three-fiber`** `packages/fiber/src/core/reconciler.ts` — best small real-world host config (~1k loc).
3. **`nodegui/nodegui`** + **`nodegui/react-nodegui`** — non-Flutter, non-RN take. Reads cleanly.
4. **`lynx-family/lynx`** (OSS Mar 2025) — `core/renderer/dom`, `core/runtime/bindings/lepus`, `core/shell`. PrimJS in `third_party/quickjs`. Best single reference for everything in this doc.
5. **`openkraken/kraken`** (archived) — `bridge/bindings/qjs` for QuickJS DOM bindings, `kraken/lib/dom` for the JS-side shim. Bindings layer is gold.
6. **`Tencent/Hippy`** — `dom/include/dom/dom_manager.h`, `framework/js/packages/hippy-react/src/renderer/host-configs.ts`. Cleanest separation of concerns.
7. **`facebook/react-native`** New Architecture — `ReactCommon/react/renderer/core/ShadowNode.h`, `ReactCommon/jsi`. Canonical "host objects without JSON" reference.
8. **`facebook/hermes`** — AOT bytecode story.
9. **`quickjs-ng/quickjs`** + **`DelSkayn/rquickjs`** — embedding ergonomics.
10. **`DioxusLabs/blitz`** — Stylo + Taffy + winit + WGPU, no JS, no React. Perfect Layer A reference; we are essentially Blitz + a JS engine + framework adapters.
11. **`servo/stylo`** — Mozilla's parallel CSS engine, embeddable.
12. **`AccessKit/accesskit`** — pushes accessible tree to Windows UIA / macOS AX / AT-SPI. Used by egui, Bevy, Slint.
13. **`pop-os/cosmic-text`** — text shaping with bidi, emoji, font fallback.
14. **`DioxusLabs/taffy`** — flex/grid/block layout in Rust.
15. Lynx whitepaper, summarised in `lynxjs.org/guide/spec.html`.
16. Sebastian Markbåge — "React's Architecture" (Fiber + reconciler gist/talk).

---

## 11. Decision summary

- **Primary integration path = `react-reconciler` host config.** Same shape for Vue (`createRenderer`), Solid (already done), and Svelte (compile-target patch). Cheap, fast, native-perf; ship `carbon-react`, `carbon-vue`, `carbon-svelte`, `carbon-solid`.
- **Secondary path = a 1500-loc DOM shim.** Element/Node/Document/Event/Observers, every operation forwarding to `core.*`. Catches Preact, Lit (tier 2), and any framework code that touches `document` directly.
- **Engine = rquickjs**, with `hermes-rs` feature flag for AOT bytecode in shipped apps.
- **Bridge = JSI-style host objects, fully synchronous, interned string keys, single thread.** No JSON, ever.
- **Layer A stack = winit + Skia + Taffy + (subset CSS, Stylo behind a flag) + AccessKit + cosmic-text.** Effectively Blitz with a different paint backend and a JS engine bolted on.
- **What we will not attempt:** a faithful HTML parser, full CSSOM cascade, iframes, Shadow DOM beyond a Lit-targeted emulation, WebGL/WebGPU app surfaces (we expose Skia canvas instead).
- **Tier-1 framework matrix (React, Vue, Solid, Preact, Svelte) clears ~80% of real-world apps** with under 5000 lines of glue across all adapters combined. That is the target.

The path is tested, the parts exist as crates, and the only original engineering is the glue. Order: Layer A → B → C → D → E:react → E:vue → E:svelte → DOM shim → Lit emulation, validating each layer with a tiny demo app before moving on.
