# Web Target — Render-Only

A narrow, deliberate scope: same DSL, no plugins, no FS, no native APIs. Useful for embeds, the docs playground, and "try this snippet" UX.

## 9.1 Why a web target at all

- The docs playground in v1 ecosystem (`production/ecosystem/09-docs-playground-scaffolding.md`) currently has to mock the engine. A real render-only target replaces the mock with the actual renderer.
- Marketing and documentation can embed live components (a `<RichText>` example, a `<Table>`) on a static HTML page without bundling Tauri.
- A "view" surface for shipped Carbon apps (read-only mode of a desktop app, accessed from a browser).

## 9.2 What "render-only" means

- Renders Char components and `draw` blocks via CanvasKit-WASM (Skia compiled to WASM).
- Reactivity, layout, scene graph, animation: all work.
- `native fn` calls: stubbed or rejected at build time. The Babel pass for the web target replaces `native fn x = plugin.cmd` with a runtime that throws "no plugins on web."
- `asset()`: works, resolves to URL.
- `worker fn`: works (web workers).
- `@needs(...)`: ignored at runtime; checked at build to ensure the app's plugin-using paths are gated by capability flags.

## 9.3 What's explicitly cut

- Plugins. Any plugin call at build time emits a warning and inserts a guarded throw; at runtime, the call rejects.
- File system, OS APIs, OS keyring, anything sandbox-relevant.
- Multi-window (a tab is the only window).
- Updater (the page is the unit of update).
- Native code-signing surface.

## 9.4 Build target

- `carbon build --target web` produces `dist/` with: `index.html`, `app.wasm` (CanvasKit), `app.js` (Char + bundle), assets folder.
- Bundle is ESM, can be loaded as `<script type="module">`.
- Bundle size target: <2 MB gzipped including CanvasKit (CanvasKit is the bulk; the v2 build prunes unused codecs).
- Optional: pre-rendered HTML snapshot for SEO (the engine renders once at build time, serialises the scene graph, ships the markup as a fallback).

## 9.5 DSL / framework deltas

- One new build flag: `web.allowPlugin = "stub" | "error"`. Default `error` (fails build if a `native fn` resolves outside a `@platform("desktop")` guard).
- Char's scheduler stays identical; only the renderer backend changes (CanvasKit-WASM vs. native Skia).
- A small shim, `@carbon/runtime-web`, provides the equivalent of `@carbon/runtime` against CanvasKit.

## 9.6 Use case: docs playground

Write a `.tsx` snippet in markdown; the docs site compiles it with `--target web`, embeds it in an iframe with Carbon-on-CanvasKit underneath. Users can edit and re-run; no Carbon CLI needed.

## 9.7 Risks

- CanvasKit feature parity. Some Skia features (specific shaders, custom GPU passes) work natively but not in CanvasKit. Mitigation: `carbon doctor --target web` reports unsupported features in the bundle.
- Bundle size pressure. Mitigation: a "minimal" CanvasKit build (no codecs, no PDF) for embed scenarios.
- Performance: WASM CanvasKit at 60 fps is achievable for small surfaces but degrades on large scenes. Mitigation: documented size envelope; Table primitive caps row count on web.

## 9.8 Effort

L. The renderer abstraction in v1 already separates the Skia backend from Char; CanvasKit is a third backend. The build pipeline is the larger piece.
