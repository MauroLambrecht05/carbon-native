# Carbon — Complete Research, Architecture & Roadmap

A consolidated reference for Carbon (carbon-native + carbon-mini): ecosystem position, benchmarking targets, multi-framework compilation strategy, 3D plan, framework features, architectural components, and a full action plan from current state through public launch.

---

## 1. Where Carbon sits in the ecosystem

### What exists today (closest neighbors)

| Project | Architecture | State |
|---|---|---|
| **Tauri** | Rust host + system webview (DOM) | Mature, the obvious comparison target |
| **Alloy** ([Alex6357/alloy](https://github.com/Alex6357/alloy)) | SolidJS in QuickJS + Rust GPUI renderer + binary IPC, no DOM | 3 commits, 61 stars, "counter-only" phase, CSS not yet rendered, no Tailwind. Architecturally closest to Carbon-mini but barely started. |
| **Dioxus + Blitz** | Rust components + native renderer (wgpu/Vello) | Working, but Rust-first, not JSX/TS |
| **Lynx** (ByteDance) | JS framework targeting native renderer, mobile-first | Different tradeoffs (kept V8-class engine) |
| **solid-skia-renderer** ([whoisryosuke](https://github.com/whoisryosuke/solid-skia-renderer)) | Solid + Skia CanvasKit | 2022 proof-of-concept, not a framework |
| **Flutter Desktop** | Skia/Impeller, own widget tree | Mature but not web-framework-based |
| **Slint, egui, Makepad** | Native Rust UI, GPU-rendered | Fast, small, but not JSX/Tailwind |

### Carbon's distinctive position

Two tracks:

- **carbon-native** — Chromium/DOM, native TS toolchain. Beats/ties Tauri because the iteration loop is one Rust pipeline (host + client), no Vite, no Node startup.
- **carbon-mini** — no DOM, Skia-rendered, QuickJS runtime, Rust GPU engine, native TS, full Solid + JSX + Tailwind DX.

Reported metrics for carbon-mini:
- ~1.5 MB binaries
- ~600 ms cold rebuild (no cache, host + client together)
- 10–50 ms warm rebuild
- Significantly lower RAM than Tauri (Tauri ~80–150 MB, Carbon target 20–40 MB range)

### Why Carbon is genuinely different

- **One pipeline, not two.** Tauri rebuilds = `cargo build` + Vite. Carbon collapses host + client into a single Rust-driven pipeline that can share work between halves. The architectural unlock — not "Rust beats Node" (marginal), but "one pipeline beats two" (large).
- **Native bindings to the Babel/PostCSS plugin ecosystem.** Tailwind, TS plugins, etc. just work because the standard plugin API is hosted natively. No reimplementation, no drift when Tailwind ships a new version.
- **QuickJS does double duty.** App runtime AND build-time plugin host, in-process, no IPC. Collapses the build/runtime split everyone else maintains.
- **Binary IPC.** ~75% smaller than JSON, transformer can emit IPC-shaped output directly, end-to-end zero-copy-ish path from JSX → render.
- **Hot reload with state preservation already works.**
- **CLI tool already exists** (carbon new / dev / build / add).

### Open architectural questions to validate

1. **Dependency handling at scale** — does 10–50 ms warm rebuild hold on a 200-file app with 50+ npm deps and a real Tailwind config?
2. **Plugin perf at scale** — 20 Babel/PostCSS plugins on every change without climbing into Vite territory.
3. **Plugin compat edge cases** — anything touching Node's `fs`/`path`/`process`. Tailwind's content scanner reads files. Need a stdlib shim or per-plugin adaptation.
4. **Source maps across the plugin chain** — chained Babel plugins are where most build tools quietly lose accuracy.
5. **TS/JSX edge cases** — decorators, generics in JSX, `satisfies`, const type params. Using `swc_core` as a library (recommended) avoids most of this.

---

## 2. The 10 Tauri apps to port and benchmark

Picked deliberately for stack/workload/dependency diversity. If Carbon holds up across all 10, the architecture is broadly validated.

### Suggested porting order (fastest signal first)

| Order | App | Why this position |
|---|---|---|
| 1 | **erikpa1/tauri_threejs** | Small. Tells you immediately if GPU workloads work in carbon-mini. |
| 2 | **Markora** | CodeMirror 6 = canonical big-npm-dep stress test for the build pipeline. |
| 3 | **Pot** *or* **Musicat** | First non-React framework — validates Vue/Svelte compat. |
| 4 | **Yaak** | First complex real React app, validates state-machine-heavy UIs. |
| 5 | **excalidraw_desktop** | Canvas/drawing perf at scale. |
| 6 | **Atomic Chat** | Streaming + markdown re-render perf. |
| 7 | **ffmpeg-gui** | Long-running native subprocess IPC + progress streaming. |
| 8 | **Cap** | Sustained high-throughput native streaming (screen capture). |
| 9 | The other of Pot/Musicat | Second non-React framework. |
| 10 | **Spacedrive** | Apex stress test. Save for last. |

### The full list

#### 1. Spacedrive — `React + Rust core`
- **Repo:** https://github.com/spacedriveapp/spacedrive
- **Stresses:** Virtualized lists with 10k+ entries, thumbnail pipeline, P2P/IPC throughput.
- **Caveat:** Rust kernel is huge. May need to port frontend only and stub backend.

#### 2. Yaak — `React + Zustand`
- **Repo:** https://github.com/mountain-loop/yaak
- **Stresses:** Form-heavy UI, streaming HTTP/gRPC/SSE, tab/pane management, code highlighting.

#### 3. Cap — `SolidJS / Solid Start`
- **Repo:** https://github.com/CapSoftware/Cap
- **Stresses:** Minimal UI + heavy native bridge (screen capture, video encoding).

#### 4. Pot — `Vue 3 + Pinia`
- **Repo:** https://github.com/pot-app/pot-desktop
- **Stresses:** Vue ecosystem compat, native OCR binding, system tray, global hotkeys.

#### 5. Musicat — `Svelte`
- **Repo:** https://github.com/basharovV/musicat
- **Stresses:** Svelte ecosystem compat, Web Audio API, native filesystem scans, ID3 tag parsing.

#### 6. Markora — `React + CodeMirror 6 + Zustand`
- **Repo:** https://github.com/kelvink96/markora
- **Stresses:** CodeMirror 6 dep tree, live markdown rendering, plugin system.
- **Alternative (Monaco):** https://github.com/DLhugly/Clif-Code

#### 7. excalidraw_desktop — `React + Excalidraw`
- **Repo:** https://github.com/ImGajeed76/excalidraw_desktop
- **Stresses:** 2D canvas perf, hand-drawn stroke rendering (roughjs), undo/redo with thousands of shapes.

#### 8. tauri_threejs — `three.js / vanilla`
- **Repo:** https://github.com/erikpa1/tauri_threejs
- **Stresses:** WebGL2 + GPU pipeline. Tauri has historic context-loss issues here.

#### 9. Atomic Chat — `TS + React + Rust`
- **Overview:** https://www.everydev.ai/tools/atomic-chat
- **Stresses:** Streaming token rendering, markdown-on-the-fly, virtualized message lists, local LLM IPC.
- **Alternatives:** https://github.com/janhq/jan · https://github.com/danielbank/tauri-mistral-chat

#### 10. ffmpeg-gui — `React + Rust + FFmpeg`
- **Repo:** https://github.com/puzzithinker/ffmpeg-gui
- **Stresses:** Custom timeline canvas, frame-accurate seek, long-running subprocess IPC with progress streaming.

### Coverage matrix

| Dimension | Coverage |
|---|---|
| Frontend frameworks | React (4), Vue (1), Svelte (1), Solid (1), three.js/vanilla (1), mixed (2) |
| DOM-heavy | Spacedrive, Yaak, Markora |
| Canvas-heavy (2D) | excalidraw_desktop |
| GPU-heavy (3D) | tauri_threejs |
| Native IPC throughput | Cap, ffmpeg-gui |
| Streaming text | Atomic Chat |
| Audio | Musicat |
| Huge dep trees | Spacedrive, Yaak, Atomic Chat |
| Heavy native bindings | Cap, ffmpeg-gui, Musicat, Pot |

---

## 3. 3D / three.js compatibility plan

### Short answer

Don't build a 3D engine from scratch. A Babel plugin alone *also* can't do it (Babel transforms syntax; runtime calls like `gl.drawElements()` need a runtime backend, not an AST rewrite). The right move is **provide a WebGPU/WebGL surface on top of your existing Rust GPU layer (wgpu)**, and three.js works.

### What three.js actually needs

three.js is layered:

- **Scene graph, math, loaders** — pure JS, no DOM dependency. Runs on QuickJS unchanged.
- **Renderers:**
  - `WebGLRenderer` needs `HTMLCanvasElement.getContext('webgl2')` → `WebGL2RenderingContext`
  - `WebGPURenderer` needs `HTMLCanvasElement.getContext('webgpu')` → `GPUDevice`
  - `CSS2DRenderer` / `CSS3DRenderer` / `SVGRenderer` — DOM-only, drop them.

### Three options, ranked

**Option 1 — WebGPU shim (best path forward)**
- Expose `wgpu` (Rust) through QuickJS bindings matching the WebGPU spec. Provide a fake `HTMLCanvasElement` whose `getContext('webgpu')` returns a `GPUDevice`.
- API surface: ~50 methods, mostly mechanical. WebGPU is much smaller than WebGL.
- wgpu is literally a Rust impl of the WebGPU spec → 1:1 binding.
- Future-proof: three.js, Babylon, react-three-fiber are all moving to WebGPU primary.
- Effort: 2–4 weeks for usable subset; months for full spec compliance.

**Option 2 — WebGL2 shim**
- Larger surface (~300 methods), stateful global GL machine.
- Pros: works with most existing three.js code today.
- Cons: implementing a 30-year-old API on a modern GPU. Use `wgpu`'s GLES backend or ship ANGLE.
- Probably skip.

**Option 3 — Custom three.js renderer (smallest effort, lowest compat)**
- Keep three.js's scene graph, write a `CarbonRenderer` (~200 lines of glue).
- Pros: smallest engineering effort, full control.
- Cons: shaders break (`ShaderMaterial`, post-processing, custom GLSL).
- Good as **first milestone**: spinning cube in a day, proves the architecture.

### Recommended order

1. **Day 1–3:** Option 3 — custom renderer. Spinning cube + glTF model.
2. **Week 2–6:** Option 1 — WebGPU shim against wgpu.
3. **Maybe never:** Option 2 — WebGL2.

### On Skia

Skia is 2D-only and parallel to the 3D path. They share the same GPU device underneath but use different command pipelines. Don't render 3D through Skia.

---

## 4. Multi-framework support strategy

### The architecture: one runtime, many syntaxes

```
Source files (.tsx, .vue, .svelte, .ts/Angular, etc.)
         ↓
   Per-framework compiler frontend
         ↓
   Carbon IR  ← one common representation
         ↓
   Solid runtime + Carbon scene graph + wgpu/Skia
```

**Carbon IR** is essentially Solid-flavored: signals, memos, effects, JSX-shaped element creation. Every framework's compiler frontend emits this IR. The runtime is one — Solid's reactive primitives plus a small per-framework runtime adapter for lifecycle differences.

This is **Mitosis in reverse**: many sources → one runtime, instead of one source → many runtimes. Architecturally novel, no production framework does this.

### Two execution models

**"Run-once + fine-grained signals"** — Solid, Vue 3 Composition API, Svelte 5 runes, Qwik, modern Angular signals. Compile *directly* to Carbon IR.

**"Re-run on update"** — React, Preact, Mithril, Vue Options API, Svelte 4 (mostly). These need **AST reactivity inference** (the "fake re-render").

### The fake re-render — AST-level reactivity inference

Instead of running the function over and over, statically analyze what depends on what at compile time, and rewrite the React code into Solid code that runs once. The function never actually re-renders; you've simulated React's API on top of fine-grained reactivity.

#### Transformation example

**Source (React):**

```jsx
function Counter({ start }) {
  const [count, setCount] = useState(start);
  const doubled = count * 2;

  useEffect(() => { console.log('count is', count); }, [count]);

  return (
    <div>
      <span>{doubled}</span>
      <button onClick={() => setCount(count + 1)}>+</button>
    </div>
  );
}
```

**Compiled output (Solid):**

```jsx
function Counter(props) {
  const [count, setCount] = createSignal(props.start);
  const doubled = createMemo(() => count() * 2);

  createEffect(() => { console.log('count is', count()); });

  return (
    <div>
      <span>{doubled()}</span>
      <button onClick={() => setCount(count() + 1)}>+</button>
    </div>
  );
}
```

Function runs **exactly once** at component mount. Re-rendering is fully simulated by Solid's fine-grained tracking.

#### Compiler passes

1. **Identify reactive bindings** — variables introduced via `useState`, `useReducer`, `useContext`, props, custom hooks that ultimately call these.
2. **Classify expressions** — any expression reading a reactive binding is reactive; assignments propagate.
3. **Wrap derived values** — `createMemo` for non-trivial expressions read more than once or used in JSX; inline `() => expr` for trivial ones.
4. **Rewrite reads** — every read of a reactive binding becomes a getter call: `count` → `count()`. Including JSX interpolations, object literals, function arguments.
5. **Lift effects** — `useEffect(fn, deps)` → `createEffect(fn)`, deps dropped (auto-tracking handles it).

#### Hook compilation table

| React API | Compile-time treatment |
|---|---|
| `useState(x)` | `createSignal(x)` |
| `useReducer(r, init)` | `createSignal(init)` + dispatch wrapper |
| `useEffect(fn, deps)` | `createEffect(fn)` (drop deps) |
| `useLayoutEffect(fn, deps)` | Solid sync effect |
| `useMemo(fn, deps)` | `createMemo(fn)` |
| `useCallback(fn, deps)` | identity (return `fn`) |
| `useRef(x)` | `{ current: x }` plain object |
| `useContext(ctx)` | Solid `useContext(ctx)` |
| `useSyncExternalStore` | Bridge: subscribe in `createEffect`, push to signal |
| `useTransition` | Solid `useTransition` |
| `useDeferredValue(x)` | Solid `useDeferredValue` |
| Reactive binding read | append `()` |
| Side effect in component body | wrap in `createEffect` |
| Custom hook | recursively compile |

#### Bail-out for un-translatable code

For genuine anti-patterns (mutating refs in body, render-as-side-effect-trigger, weird closure tricks), provide a **bail-out marker** that uses shadow re-render fallback for that component only:

```jsx
'use shadow-render';

function WeirdComponent() {
  // shadow re-render path: function actually re-runs
}
```

Most apps will never use this. Best of both worlds: idiomatic code gets Solid-tier perf via AST compilation; weird code still works via shadow re-render.

### Per-framework plan

| Framework | Effort | Approach | Priority |
|---|---|---|---|
| Solid | days | Direct (Carbon IR is Solid-shaped) | Day 1 (baseline, free) |
| Vue 3 (Composition + SFCs) | 4–8 weeks | Direct compile; ref→signal, computed→memo, watch→effect | Phase 2 #1 |
| Svelte 5 (runes) | 6–10 weeks | Direct compile; $state→signal etc. Skip transitions in v1. | Phase 2 #2 |
| Preact | +1–2 weeks after React | Same as React, smaller surface | Phase 2 #3 (with React) |
| React 18/19 | 6–10 weeks | AST reactivity inference; bail-out for edge cases | Phase 2 #3 |
| Qwik | 3–4 weeks | Direct compile; drop resumability (irrelevant for desktop) | Phase 3 |
| Alpine.js | 3–5 weeks | Custom HTML loader, x-* attributes → Carbon IR | Phase 3 |
| Svelte 4 | +4–6 weeks after Svelte 5 | Reuse Svelte's existing reactivity analysis pass | Phase 3 |
| Vue Options API | +2–4 weeks after Vue Composition | Compile each option to Composition equivalents | Phase 3 |
| Lit | 6–10 weeks | Tagged-template parser; @property→signal | Phase 4 |
| Angular (modern, signals + standalone) | 3–6 months | Template parser; DI container; RxJS↔signal bridge. Skip NgModules and zones. | Phase 5 / community |

### Per-framework mapping highlights

#### Vue 3
- `ref(x)` → `createSignal(x)`
- `computed(fn)` → `createMemo(fn)`
- `watch` / `watchEffect` → `createEffect`
- `<template>` → JSX
- `v-if` / `v-for` → `<Show>` / `<For>`
- `v-model="x"` → two-way bind compile
- `<Teleport>` → Carbon scene-graph portal
- Options API: `data` → refs, `methods` → functions, `computed` → memos, `watch` → effects

#### Svelte 5
- `$state(x)` → `createSignal(x)`
- `$derived(fn)` → `createMemo(fn)`
- `$effect(fn)` → `createEffect(fn)`
- `$props()` → component props
- `bind:value` → two-way bind compile
- `use:action` → Solid `use:` directive (same syntax)
- Transitions: reimplement on Solid

#### Svelte 4
- Static analysis: `let count = 0` → `createSignal` if reassigned/reactive
- `$:` blocks → `createMemo` (value) or `createEffect` (side effect)
- Adapt Svelte's existing reactivity analysis

#### Qwik
- Drop `$` lazy boundaries (irrelevant for desktop)
- `useSignal` → `createSignal`, `useStore` → store, `useTask$` → effect
- Keep template/JSX, drop resumability

#### Alpine
- Source files are HTML; custom loader required
- `x-data` → component scope with signals
- `x-show` / `x-if` → `<Show>`; `x-for` → `<For>`
- `x-model` → two-way bind; `x-bind:` / `x-on:` → reactive props/handlers

#### Lit
- `@property` → signal per property
- `render()` → wrap in `createEffect` updating scene
- `html\`...\`` → compile-time tagged-template parsing → JSX equivalent
- Decorators required in transformer

#### Angular (modern)
- Modern Angular signals API → Solid signals 1:1
- `@Component` decorator → function component
- Templates → custom parser → JSX
- DI: implement Carbon DI container
- RxJS Observables → bridge to signals
- Skip NgModules, zone.js, legacy change detection

### Honest scope statement

The architecture handles the *language and reactivity* universally. It does **not** handle the *ecosystem*:

- DOM-coupled component libraries (calling `getBoundingClientRect`, `MutationObserver`, etc.) won't work in carbon-mini regardless of framework.
- Framework internals (`react-reconciler`, `@vue/runtime-internals`, `svelte/internal`) won't work.
- Server-side rendering features (Qwik resumability, RSC, SSR streaming) are irrelevant for desktop.

Pitch: **"Carbon-mini supports the language of every major framework via universal compilation to Solid's runtime. Component libraries that work without DOM access work; libraries that need DOM access don't, regardless of framework."** That's defensible and honest.

---

## 5. Architectural components still missing (the core infrastructure)

These are *architecture*, not features. Without them, Carbon is an incomplete runtime, regardless of how polished the surface is. Eighteen pieces, grouped by where they live.

### A. Render-side architecture

#### 1. Reconciler / scene-graph diff algorithm
The equivalent of dom-expressions for Carbon's scene graph. Inserts/removes/moves nodes efficiently, handles keyed lists, batches mutations within a frame, maintains stable identity for refs. ~1 month.

#### 2. Frame scheduler
Vsync sync, coalesce signal updates within frame into one render, distinguish "must paint now" (input response) from "can paint next frame" (animation), backpressure when GPU is behind.

#### 3. Input pipeline + hit testing
OS-event normalization, hit-test traversal of scene graph (geometry + clip + transform + z-order), synthetic event dispatch (capture/bubble), pointer capture, hover state machine. ~1–2 months. One of the most complex pieces.

#### 4. Focus management
Focus traversal order, focus rings, focus traps (modals), focus restoration, programmatic focus.

#### 5. Compositor / layer system
Which subtrees become GPU layers, when to invalidate, how effects (blur, drop-shadow) compose, VRAM budget. Skia gives primitives; *policy* is yours.

#### 6. Style resolution + pseudo-state engine
`:hover`, `:focus`, `:active`, `:disabled` as runtime states. `dark:`, `md:`, `lg:` media-query variants. `data-[state=open]:` attribute selectors. Conditional class merging at runtime. More than "Tailwind compile to style struct."

#### 7. Render command pipeline / IPC framing
What flows over binary IPC: scene-graph diff? Full tree? Recorded draw calls? Granularity, backpressure, frame coalescing across IPC boundary. Decide once.

### B. Runtime / interop architecture

#### 8. Memory management QuickJS ↔ Rust
Finalizers when QuickJS objects die, weak references both directions, reference counting for shared resources, dev-mode leak detection.

#### 9. Concurrency / threading model
QuickJS event loop thread, layout thread, render thread, worker threads, async task pool (Tokio). Single-threaded for v1 is fine; document the ceiling.

#### 10. Module loader / runtime dependency graph
Static, dynamic, or hybrid. Affects bundle layout, HMR boundaries, code splitting.

#### 11. State persistence protocol
Generalization of the HMR state preservation already built. Same primitive serves: HMR, app-quit-restart restore, time-travel debugging, crash recovery.

#### 12. IPC schema versioning
Schema-on-the-wire with versioning, schema generation from single source, forward compat policy.

#### 13. Permission / sandbox model
File system scopes, network origins, shell access, clipboard, notifications. Capability-based or allowlist-based. Affects every native binding.

#### 14. GPU resource management
Texture atlas, shader cache, glyph atlas, VRAM budget + eviction policy, resource lifecycle tied to scene-graph node lifecycle.

#### 15. Render backend abstraction
Pluggable backends: Skia/wgpu primary, headless for tests, possibly Metal-direct/D3D-direct, software fallback. `RenderBackend` trait now even if only one implementation.

### C. Cross-cutting / process architecture

#### 16. Process / lifecycle owner model
Single-process vs multi-process vs embeddable. Single-process for v1. Document assumption.

#### 17. Crash isolation + error propagation
Unhandled JS error → component error boundary catches. Rust panic in IPC handler → recover or report. GPU device lost → recreate, restore textures, keep app running.

#### 18. Async / Suspense integration
Solid's Suspense + frame scheduler interaction, IPC for native async work, persistence of suspended state across HMR.

### Priority among the 18

**Critical path (non-optional for v1):**
1. Reconciler (#1)
2. Frame scheduler (#2)
3. Input + hit testing (#3)
4. Focus management (#4)
5. Style + pseudo-state engine (#6)
6. Compositor / layer system (#5)
7. Memory management QuickJS↔Rust (#8)
8. Render command pipeline (#7)

**Important but partially deferrable:**
9. Concurrency model (#9)
10. State persistence protocol (#11)
11. GPU resource management (#14)
12. Async/Suspense integration (#18)

**Decisions to lock in but not necessarily fully implement:**
13. Module loader model (#10)
14. IPC schema versioning (#12)
15. Permission model (#13)
16. Render backend abstraction (#15)
17. Process model (#16)
18. Crash isolation (#17)

---

## 6. Features still missing (above architecture, below polish)

### Tier 1 — framework is unusable without

1. **Routing** — Carbon-native router using scene graph, not `window.history`. Route definitions, navigation, params, query strings, nested routes, guards, lazy loading. ~2 weeks.
2. **Layout engine** — integrate **Taffy** (Rust, flexbox + grid). Without it, Tailwind classes don't position anything. ~1 week + ongoing tuning.
3. **Text input system** — *the* multi-month problem in no-DOM frameworks. Cursor/selection, IME (CJK input), clipboard, per-field undo/redo, autocomplete. Skipping IME = unusable in CJK markets. ~2–4 months.
4. **Component primitives** — Button, Input, Textarea, Select, Checkbox, Radio, Switch, Slider, Dialog, Popover, Dropdown, Tabs, Tooltip, ContextMenu, Accordion, Tree, ScrollArea, Toast. Steal Radix's API design. ~1–2 months.
5. **Native API plugin surface** (the Tauri checklist):
   - File system (read/write/dialog)
   - Clipboard (text + images)
   - Notifications
   - Dialog (alert, confirm, file picker)
   - Shell (open URL, run command)
   - OS info / paths
   - Window (create, resize, focus, fullscreen, always-on-top)
   - Global shortcut
   - System tray
   - Deep linking / single-instance
   - HTTP fetch with proper TLS
   ~6–8 weeks total, parallelizable.
6. **Window management** — multi-window, child/modal windows, transparent/blurred backgrounds (vibrancy/mica), fullscreen, frameless with custom titlebar, drag regions. ~2 weeks.
7. **Networking primitives** — `fetch`, `WebSocket`, SSE shims that reach into Rust for actual I/O. ~2 weeks.
8. **Asset pipeline** — fonts (load + Skia font manager + fallback chains for CJK/emoji), images (PNG/JPEG/WebP/AVIF), SVG (resvg). ~3–4 weeks.
9. **Error boundaries + dev error overlay** — proper TSX path/line/source-mapped stack trace, click-to-open. ~2 weeks.
10. **DevTools** — component tree inspector, signal inspector, render profiler. Separate window connected via IPC. ~1 month basic, ongoing.

### Tier 2 — will get bug reports immediately if missing

11. **Persistence layer** — SQLite via `rusqlite`, KV store on top, migration helpers. ~1–2 weeks.
12. **Animation system** — `createAnimation` hook driving signals over time with easing. Look at Motion One. ~2 weeks basic, longer for spring/gesture.
13. **Accessibility tree** — macOS AXUIElement, Windows UI Automation, Linux AT-SPI. Months of work. Increasingly a legal requirement (ADA, EAA). ~2–3 months.
14. **i18n / localization** — locale detection, translate function, plural rules, number/date formatting, RTL (interacts with Taffy layout). ~3–4 weeks full; ~1 week basic.

### Tier 3 — deferrable past v1

- Plugin system for Carbon (third-party native modules)
- Worker threads / background tasks
- Crash reporting + symbol upload
- Telemetry hooks (opt-in, privacy-first)
- Mobile (iOS/Android) — major separate track
- Embedded scripting

### Already built (don't repeat)

- Hot reload with state preservation
- CLI tool (`carbon new` / `dev` / `build` / `add`)
- Native bindings to Babel/PostCSS plugin ecosystem
- QuickJS + binary IPC + Rust GPU engine + Skia
- Solid + JSX + Tailwind compile pipeline
- Benchmark harness (10 automated tests vs Tauri)

---

## 7. Strategic position vs Tauri

### Where Carbon clearly wins
- **Performance** on every metric simultaneously (binary, startup, RAM, rebuild)
- **Iteration speed / DX** — single Rust pipeline beats Vite + cargo
- **Cross-platform rendering consistency** — Skia/wgpu vs system webview variation
- **3D / GPU stability** — wgpu directly vs flaky webview WebGL
- **Architectural elegance** — "one runtime, many syntaxes, no DOM" is sharp

### Where Tauri keeps an edge
- **Ecosystem reach** — anything that runs in a browser. Carbon-mini supports the *language* of every framework but not the *DOM-coupled ecosystem* (no shadcn, no Mantine, no Monaco). Single biggest gap; not closeable by engineering, only by category positioning.
- **Maturity** — years of bug reports, audited security model, production deployments at scale.
- **Mobile** — Tauri 2 ships iOS/Android.
- **Trust / brand** — used by Cap, Spacedrive, Yaak. Carbon needs to earn this.
- **Plugin ecosystem** — 120+ official/community plugins.

### Per-app-category verdict

| App type | Better in Carbon-mini? |
|---|---|
| Dashboard / data viz | Yes, decisively |
| File manager (Spacedrive-class) | Yes |
| Media player | Yes |
| LLM chat | Yes |
| 3D / game-adjacent | Yes |
| Markdown editor | Yes (own editor) or No (depends on TipTap) |
| API client | Yes |
| Code editor (Monaco/CodeMirror-dependent) | **No** — go carbon-native |
| Browser-style apps (Chromium-feature-dependent) | **No** — Tauri wins |
| Embedding existing canvas libs (Excalidraw/tldraw) | Depends on fork-or-reimplement |

### The framing
- **Carbon-mini** replaces Tauri for everything that doesn't need DOM (~70% of desktop apps).
- **Carbon-native** replaces Tauri for everything that does (~30%), still beats Tauri on iteration speed.
- **Tauri** survives in the niche where Chromium-specific behavior is load-bearing (small slice).

If Carbon ships polished + AST compiler + flagship app: **category-redefining**, not marginal.

### What turns "technically better" into "people use it"
1. **One flagship app shipped to real users with measurable success.** Linear/Notion/screen-recorder class. Frameworks become credible through apps.
2. **Reproducible benchmark anyone can clone.** Same app in Tauri and Carbon, side by side.
3. **Documentation that actually works.** Tauri's bar is high; clear it. Honest "when not to use Carbon" page builds trust.

### Hardest pill
Adoption isn't determined by being better. It's better + discoverable + trusted + low-friction + community + staying power. Tauri took years. Plan for years too.

---

## 8. Risks and gotchas to track

- **Spacedrive is a months-long port** at full fidelity. Scope realistically.
- **WebGL/Skia framing in benchmarks** — disclose substitution when comparing 3D paths. "three.js in webview" vs "native scene in Carbon" is fair only if explicit.
- **Atomic Chat repo URL** wasn't directly in search results. Verify before starting; alternates: Jan, tauri-mistral-chat.
- **Source maps across native plugin chain** — silent killer of custom toolchains. Test explicitly.
- **carbon-native becoming the dumping ground.** Discipline: identical surface API between native and mini, or the two-track story collapses into "just use the DOM one."
- **Text input + accessibility are the two longest poles** in carbon-mini's tent. Each is multi-month. Easy to underestimate. Start scoping now.
- **Plugin perf at scale** — 20 Babel/PostCSS plugins on every change without climbing into Vite territory.
- **Plugin compat (Node stdlib)** — Tailwind's content scanner reads files. Need a stdlib shim.
- **TS edge cases** — decorators, generics in JSX, `satisfies`, const type params. Use `swc_core` for parsing.
- **Memory leaks across QuickJS↔Rust boundary** — design ownership protocol upfront.

---

## 9. Full action plan

### Stage 0 — already done
- ✅ Hot reload with state preservation
- ✅ CLI tool
- ✅ Native bindings to Babel/PostCSS plugin ecosystem
- ✅ QuickJS + binary IPC + Skia/Rust GPU engine
- ✅ Solid + JSX + Tailwind pipeline
- ✅ Benchmark harness vs Tauri (10 tests)

### Stage 1 — close architectural gaps (the 18 from §5, critical path first)
1. Reconciler / scene-graph diff
2. Frame scheduler with vsync
3. Input pipeline + hit testing
4. Focus management
5. Style resolution + pseudo-state engine
6. Compositor / layer system
7. QuickJS↔Rust memory management
8. Render command pipeline (lock IPC framing decisions)

Plus design (don't fully build) #10, #12, #13, #15, #16, #17.

### Stage 2 — build out features (Tier 1 from §6)
1. Layout engine (Taffy)
2. Component primitives (Radix-style API)
3. Text input system (start now — longest pole)
4. Routing
5. Native API surface (file system, clipboard, dialog, notifications, shell, window, tray, shortcuts, deep links, fetch)
6. Networking shims (fetch, WebSocket, SSE)
7. Asset pipeline (fonts + images + SVG)
8. Window management
9. Error boundaries + dev error overlay
10. DevTools (basic)

### Stage 3 — dependency handling + benchmark a "big app"
- Per-file content-hash caching (persistent on disk)
- Plugin-pass merging to avoid redundant traversal
- Node stdlib shim for plugins that read files
- Source map continuity across plugin chain
- Build the "big app" benchmark target — markdown editor or Linear-clone with 200+ files, 50+ npm deps, real Tailwind config
- Validate 600 ms cold / 10–50 ms warm hold on real app

### Stage 4 — port the 10 Tauri apps in order
1. erikpa1/tauri_threejs
2. Markora
3. Pot or Musicat
4. Yaak
5. excalidraw_desktop
6. Atomic Chat
7. ffmpeg-gui
8. Cap
9. The other of Pot/Musicat
10. Spacedrive

Run benchmarks after each. Document deltas. Lock methodology before publishing numbers (cold/warm definitions, what's measured, hardware, OS, Tauri version + flags).

### Stage 5 — multi-framework support
Solid is free. Then in order:
1. Vue 3 (Composition + SFCs)
2. Svelte 5 (runes)
3. React + Preact (AST reactivity inference + bail-out)
4. Qwik (drop resumability)
5. Alpine
6. Svelte 4 + Vue Options API (compile to corresponding modern API)
7. Lit
8. Angular (modern only — community-maintained option)

### Stage 6 — Tier 2 features
- Persistence (SQLite)
- Animation system
- Accessibility tree (start before launch — 2–3 months)
- i18n basics

### Stage 7 — 3D / WebGPU
- Day 1–3: custom three.js renderer (spinning cube + glTF demo)
- Week 2–6: WebGPU shim against wgpu
- Skip WebGL2 (announce WebGPU-only support)

### Stage 8 — production pipeline + polish
- Code signing (Authenticode + Developer ID + notarization)
- Installers (MSI/MSIX/DMG/PKG/AppImage/deb/rpm)
- Auto-update
- Stability hardening, regression test suite
- Documentation site
- Examples (the 10 ported apps as living examples)
- Landing page, demo video, FAQ

### Stage 9 — flagship app
- Pick one of the 10 ports (best candidates: a Linear-class task app, a screen recorder, a markdown editor)
- Polish to ship-quality
- Release as a real product
- The framework story is told through this app

### Stage 10 — open-source + launch
- Quietly open repo; let trusted people poke for 2–4 weeks
- Pre-write FAQ ("Why not Tauri?", "Why not Flutter?", "Does it support library X?", "How to migrate from Electron?", "What's the catch?")
- Launch with 2-minute video at top of README
- HN/Reddit/Twitter coordinated same day
- Reproducible benchmark repo public

### Stage 11 — sustainability
- Funding model (open-core: paid cloud features, paid commercial license, paid native modules)
- Contributor onboarding (CONTRIBUTING.md, issue templates, triage)
- Public roadmap

---

## 10. Definitive priority call

If solo and forced to pick one thing at a time, the order is:

1. Architectural critical path (§5 #1–8) — without these the foundation is unstable
2. Layout engine (Taffy) — Tailwind doesn't work without it
3. Text input system — start the long pole now, it runs in parallel
4. Component primitives basic 10 — needed to test everything else
5. Native API surface (parallelizable across many small bindings)
6. Dependency handling + big app benchmark — validate perf claims on real load
7. AST reactivity inference for React (the "fake re-render") + Vue + Svelte 5 — multi-framework story
8. Port the 10 Tauri apps with measurements at each step
9. 3D path: custom renderer first, then WebGPU shim
10. Tier 2 features (persistence, animation, i18n, a11y starting)
11. Production pipeline (code signing, installers, auto-update)
12. Flagship app to ship-quality
13. Documentation + benchmark repo
14. Open-source launch

**Don't go wide too early.** Pick depth over breadth until the toolchain is bulletproof on one OS with one flagship app.

---

## 11. Sources / references

- [Awesome Tauri (official)](https://github.com/tauri-apps/awesome-tauri)
- [Made with Tauri](https://madewithtauri.com/)
- [Tauri vs Electron 2026 comparison](https://tech-insider.org/tauri-vs-electron-2026/)
- [Spacedrive](https://github.com/spacedriveapp/spacedrive)
- [Yaak](https://github.com/mountain-loop/yaak)
- [Cap](https://github.com/CapSoftware/Cap)
- [Pot](https://github.com/pot-app/pot-desktop)
- [Musicat](https://github.com/basharovV/musicat)
- [Markora](https://github.com/kelvink96/markora)
- [excalidraw_desktop](https://github.com/ImGajeed76/excalidraw_desktop)
- [tauri_threejs](https://github.com/erikpa1/tauri_threejs)
- [ffmpeg-gui](https://github.com/puzzithinker/ffmpeg-gui)
- [Atomic Chat overview](https://www.everydev.ai/tools/atomic-chat)
- [Jan (LLM alt)](https://github.com/janhq/jan)
- [tauri-mistral-chat](https://github.com/danielbank/tauri-mistral-chat)
- [Clif-Code (Monaco alt)](https://github.com/DLhugly/Clif-Code)
- [Alloy (closest neighbor)](https://github.com/Alex6357/alloy)
- [solid-skia-renderer (PoC)](https://github.com/whoisryosuke/solid-skia-renderer)
- [Mitosis (inverse architecture)](https://github.com/BuilderIO/mitosis)
- [Taffy (layout engine)](https://github.com/DioxusLabs/taffy)
