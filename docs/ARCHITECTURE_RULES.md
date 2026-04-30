# Carbon architecture rules

A simple test for "where does this belong?" — before any new feature is built,
classify it against the four layers below. If it doesn't fit a layer, push back
on adding it.

---

## Layer 1 — `carbon-mini.exe` (the kernel)

The minimal runtime binary. Target size: ≤ 1.5 MB.

**Allowed in carbon-mini:**

- Window + pixel surface (`tao` + `softbuffer`)
- 2D rasterizer (`tiny-skia`)
- Layout engine (`Taffy`)
- Text rasterizer (`fontdue`)
- JS engine (`rquickjs`)
- Bundle loader (`.qbc.zst` → `JS_EvalFunction`)
- HMR (file-watch + re-eval)
- **Plugin loader** (`libloading` + C-ABI dispatcher)
- Core JS API: `mount`, `createPersistentSignal`, `<view>`, `<text>`, `<button>`
- Stable C-ABI definition (the contract — plugins implement against this)

**Forbidden in carbon-mini:**

- Audio. Image. Video. 3D / GPU. Network / HTTP. Database. Notifications. Tray.
- Anything framework-specific (React internals, Vue internals, etc.)
- Anything that calls a third-party crate beyond the list above
- Anything that adds more than ~20 KB to the binary

**Test**: "If I removed this, could the user still mount Solid JSX into a window
and see `<text>hello</text>`?" If yes → it doesn't belong in mini.

---

## Layer 2 — Native plugins (`.dll` / `.so`)

Compiled native code that ships **separately** from carbon-mini. Loaded at
runtime via the C-ABI, only when the app's `[plugins]` section requests them.

**What goes here:**

- Anything that needs Rust/native code AND runs at app runtime
- Audio (cpal), image (image-rs), GPU/3D (wgpu), HTTP (reqwest), SQLite,
  notifications, system tray, clipboard, file dialogs
- Anything that needs the render pipeline (`before_paint` / `after_paint` hooks)
- Anything that needs background threads (audio, file watcher, network IO)

**How they ship:**

- Prebuilt `.dll` / `.so` per platform per runtime version
- `carbon add <plugin>` downloads the matching prebuilt binary into the user's
  app or alongside the carbon-mini binary
- Each plugin declares its own capability requirements in `[plugin] capabilities`

**Test**: "Does this need to do something *at runtime* that pure JS can't?"
If yes → native plugin.

---

## Layer 3 — npm / pure-JS packages

Plain JS code shipped through npm. Bundled into the app's `dist/bundle.qbc.zst`
at build time. Zero binary impact on carbon-mini.

**What goes here:**

- Anything pure JS (no `node-gyp`, no `.node` files)
- WASM-bundled libraries (works in QuickJS once `WebAssembly` is enabled)
- DOM-decoupled libraries: three.js (scene + math), Solid, lodash, date-fns
- Framework bridges: solid-three-fiber, future React→Solid AST
- Application-level helpers: routers, state libraries, validation

**Test**: "Is the entire library just JavaScript I could read in node_modules?"
If yes → npm package.

---

## Layer 4 — Build / Babel / Vite plugins

Code that runs at **bundle time**, never at app runtime. Zero runtime cost.
Outputs a transformed bundle.

> See `docs/BUILD_PLUGINS.md` for the canonical plugin chain, what each
> plugin does, and how to add a new one.

**What goes here:**

- Source transformations (Tailwind extraction, JSX preset-solid, custom transforms)
- Import rewriters (`carbon:*` resolution, ink shim, math import rewriter)
- Asset handling (GLSL/WGSL/PNG imports → injected bytes or URLs)
- Dev-only code injection (error overlay, devtools bridge — stripped in prod)
- Capability validation (build error if user imports `AudioContext` but doesn't declare `audio` in plugins)
- Source-map continuity across the plugin chain

**Test**: "Can this be done by transforming the bundle once at build time, with
no runtime side effects?" If yes → build plugin.

---

## Decision tree (use this when adding any feature)

```
What's the new thing?
│
├── "Just JS, no native code"           → Layer 3 (npm package)
│
├── "JS + a build-time transform"       → Layer 4 (Babel/Vite plugin)
│
├── "JS + needs system-level native"    → Layer 2 (native plugin)
│   (audio, GPU, file dialogs, etc.)
│
└── "Truly fundamental UI primitive"    → Layer 1 (carbon-mini core)
    (window, layout, JSX intrinsic, JS engine)
```

**99% of new features are Layers 2, 3, or 4.** Layer 1 changes should be
exceptional and reviewed against the size budget.

---

## Stable C-ABI rule

Once a plugin ABI version ships, it never breaks within a major version. Adding
new functions is fine; changing existing function signatures or struct layouts
isn't. Plugins compiled against carbon-plugin-sdk v1.0 must keep working in
v1.x. Major version bumps require all plugins to recompile.

The C-ABI is **the contract** between Layer 1 and Layer 2. Treat it like a
public API surface.

---

## Ecosystem split

```
carbon-native repo                     external plugin repos
├── runtimes/
│   └── mini/            Layer 1       carbon-audio/        Layer 2
├── packages/                          carbon-image/        Layer 2
│   ├── mini-runtime/    Layer 3       carbon-canvas/       Layer 2
│   ├── carbon-sdk/      contract      carbon-http/         Layer 2
│   ├── vite-plugin-*/   Layer 4       carbon-sqlite/       Layer 2
│   └── solid-three-     Layer 3       (each one is its own repo,
│       fiber/                          its own release schedule,
└── examples/                           its own version)
```

Built-in plugins (audio/image/canvas) currently live in this repo for
convenience; they get extracted into their own repositories once the SDK is
stable. The runtime never depends on any plugin at the source level.

---

## See also

- `OVERVIEW.md` — how the layers fit together end-to-end
- `BUILD_PLUGINS.md` — Layer 4 details (the `carbon:*` import chain)
- `PLUGIN_LOADER.md` — how Layer 2 plugins are loaded at runtime
- `PLUGIN_AUTHOR_GUIDE.md` — writing a Layer 2 plugin
- `PLUGIN_MARKETPLACE.md` — distributing and installing plugins
- `NATIVE_BINDINGS.md` — what npm/native patterns work where
