# 07 — Mobile and WASM Targets

## A. Mobile feasibility

**Problem.** Carbon's architecture (Rust engine + Skia + plugin .dlls)
is desktop-shaped. Mobile imposes constraints — no arbitrary subprocess
spawning on iOS, restricted dynamic loading, app-store review, OS-level
permissions distinct from `@needs`, and lifecycle events (background,
suspend) that desktop ignores.

**Prior art.**
- *Flutter* — mobile-first; Skia + Dart on Android, Skia + Dart on iOS;
  recently desktop. Architecture decisions favored mobile from day one.
- *React Native* — mobile-first; native widgets, not Skia. Iterated
  toward desktop. Bridge model now JSI.
- *Tauri Mobile (alpha-ish)* — webview-based; mobile is a webview host
  with limited plugin support.
- *Compose Multiplatform* — Kotlin + Skia on iOS via Skiko; reasonably
  successful.

**Options.**
1. *Don't target mobile.* Carbon is a desktop framework; ship that
   well. Allows simpler decisions everywhere.
2. *Mobile target with reduced plugin model.* Plugins are static-
   linked at build (no dynamic loading). Capabilities map to OS
   permissions where possible. Reuse engine + framework largely
   unchanged.
3. *Mobile-first redesign.* Treat mobile as a peer; design lifecycle,
   threading, and permissions for the most-restrictive case.

**Recommendation.** Option 2 as a future target, after the desktop
story stabilizes. Static-linking plugins on mobile is what Tauri
Mobile, React Native and Capacitor all converged on.

**What changes for mobile.**
- *Plugins:* static-linked; `plugin.toml` consumed at build; ABI story
  (05) becomes much easier because everything is one cargo workspace.
- *Capabilities:* `@needs` plus OS permission prompts; the lockfile
  drives `Info.plist` / `AndroidManifest.xml` generation.
- *Lifecycle:* scheduler must respect background/foreground; effects
  may pause; `worker fn` must be cancelable.
- *Window model:* one window typically; multi-window is iPadOS-only.
- *IPC:* in-process only; no isolated plugins.
- *Hot reload:* iOS forbids JIT; reload of JS only, no native reload.

**Effort.** Multi-quarter.

## B. WASM target

**Problem.** Running Carbon in a browser. The engine is Rust + Skia,
which compiles to WASM (CanvasKit ships at ~6MB compressed). Plugins
can be WASM modules. The framework Char is portable JS. Capabilities
map to web APIs.

**Prior art.**
- *Skia CanvasKit* — Skia compiled to WASM; reference for size/perf.
- *Flutter Web* — Dart compiled to JS or WASM; ships CanvasKit; mixed
  reception (large, perf trails native).
- *Bevy on WASM* — works; tooling story still rough.
- *WebAssembly Component Model* — relevant for plugin portability (05).

**Options.**
1. *No WASM target.* Carbon is a desktop runtime. Done.
2. *WASM target with a feature subset.* No `worker fn` (or mapped to
   web workers), no FS plugins, no native windows. Char + DSL + Skia
   compile through; plugins are WASM components.
3. *WASM-first parity.* Whatever the desktop runtime does, the WASM
   runtime does. Multi-quarter and probably impossible (file system
   and shell will not exist in browser).

**Recommendation.** Option 2 as a long-term goal. Useful for demos,
documentation playgrounds, certain enterprise deployment scenarios. Not
the primary target.

**What changes for WASM.**
- *Engine:* Skia via CanvasKit; the Rust engine compiles to WASM.
- *Plugins:* WASM components only; native plugins not loadable.
- *`worker fn`:* maps to Web Worker; structured clone semantics
  inherent.
- *Capabilities:* `fs:read` is a no-op or maps to OPFS; `clipboard`
  maps to the Async Clipboard API; permission strings might require a
  separate "web" namespace.
- *Hot reload:* Vite already.
- *Window model:* one "window" per page; multiwindow via popups maybe.

**Effort.** Initial POC M. Production-quality multi-quarter.

## C. Strategic note

A small structured DSL plus a compile-time framework plus Skia is
exactly the shape that succeeds on multiple targets. Compose
Multiplatform proved this trajectory. Whether to *invest* in mobile and
WASM is a product question; *not foreclosing* on them via early
architectural decisions is a technical question, and the answer is keep
both doors open by:

- Treating dynamic plugin loading as one strategy among several
  (statically-linked is also a build mode).
- Keeping the JS<->Rust boundary serializable (so it can become
  WASM<->WASM later).
- Avoiding desktop-OS-specific assumptions in the scheduler (tying to
  vsync via an abstract `FrameClock`, not directly to a Win32 API).
