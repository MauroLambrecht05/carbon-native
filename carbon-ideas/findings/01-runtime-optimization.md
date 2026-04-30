# Tauri Runtime Optimization

A deep technical reference for engineers building a custom desktop runtime — or trying to squeeze every last millisecond and megabyte out of an existing Tauri 2 application. This document assumes Rust fluency, familiarity with async runtimes, and prior exposure to Electron's pain points.

---

## 1. Binary Size & Startup

### 1.1 Why Tauri starts small

Tauri's single biggest architectural win over Electron is the absence of a bundled browser. Electron ships a full Chromium build (~150 MB before compression, ~80 MB after). Tauri instead binds to the OS-provided WebView:

| Platform | WebView | Cold-start (empirical) |
|----------|---------|------------------------|
| Windows  | WebView2 (Edge Chromium, Evergreen) | 80–180 ms |
| macOS    | WKWebView (Safari/WebKit)            | 40–90 ms  |
| Linux    | WebKitGTK 2.x                        | 120–300 ms (varies wildly with distro) |

The Rust host binary itself can be brought below 3 MB (and often under 1.5 MB stripped) for a "hello world" Tauri shell. The additional ~5–8 MB of total install size comes from the embedded frontend assets, icon resources, and the Tauri updater scaffold.

### 1.2 Cargo release profile

The single highest-leverage change is the release profile in `Cargo.toml`. A canonical, aggressive Tauri 2 profile:

```toml
[profile.release]
codegen-units = 1      # Whole-crate codegen → better inlining, slower build
lto = true             # Or "fat" — link-time optimization across crates
opt-level = "z"        # "z" optimizes for size; "s" is a milder size pass; "3" optimizes for speed
panic = "abort"        # Drops the unwinding tables (~5–15% size reduction)
strip = true           # Strips symbols (Rust 1.59+) — equivalent to `strip` post-build
incremental = false    # Already default in release
debug = false
overflow-checks = false

[profile.release.package."*"]
opt-level = "z"        # Apply size opt to all transitive dependencies too
```

Trade-offs to internalize:

- `opt-level = "z"` versus `"s"` versus `"3"`: `"z"` is the smallest but disables loop vectorization and aggressive inlining. For a Tauri host that mostly orchestrates I/O and IPC, `"z"` is usually fine. If you have a hot CPU path (image decode, audio DSP, crypto), pin that crate to `opt-level = 3` via `[profile.release.package.<crate>]`.
- `lto = true` vs `lto = "fat"` vs `lto = "thin"`: `"fat"` is what `true` resolves to; `"thin"` is faster to build with most of the gains. For shipping builds, use `"fat"`.
- `codegen-units = 1` adds 30–60% to compile time but unlocks cross-module inlining.
- `panic = "abort"` is incompatible with code paths that rely on `catch_unwind`. Tauri itself does not, but verify any FFI shims.

### 1.3 Post-link size shaving

Beyond the profile:

- **`cargo bloat --release --crates`** to find which dependencies dominate.
- **`twiggy`** for WASM, **`bloaty`** for native binaries.
- **`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`** on Windows avoids the console subsystem.
- **UPX**: viable on Linux/Windows for an additional 50–70% compression, at the cost of slower startup (decompression) and AV false positives. Generally not recommended for distributed apps.
- **`wee_alloc` or `mimalloc`**: replacing the default allocator can change binary size meaningfully. `mimalloc` is faster but ~80–150 KB larger; `wee_alloc` is tiny but slow. For a desktop app, the system allocator (or `mimalloc`) is usually the right call.
- **Feature-gate Tauri itself**: the `tauri` crate exposes dozens of features (`tray-icon`, `protocol-asset`, `dialog`, `notification`, `clipboard-manager`, etc.). Disable defaults and opt in:

```toml
[dependencies]
tauri = { version = "2", default-features = false, features = ["wry", "compression"] }
```

### 1.4 Lazy subsystem initialization

Tauri 2 splits the legacy "allowlist" (v1) into per-plugin crates. This means you only pay the cost — both binary and runtime — of plugins you explicitly add via `tauri-plugin-*`. The `Builder::default()` call in `main.rs` is intentionally minimal; everything else is opt-in:

```rust
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Defer heavy work off the main thread
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                init_database(&handle).await;
                preload_caches(&handle).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

The `.setup()` closure runs *before* the WebView shows. Anything synchronous and slow there delays first paint. Push it to `async_runtime::spawn` and surface readiness via an event.

### 1.5 WebView cold-start cost

The single largest variable in your perceived startup is not your Rust code — it is the WebView host.

- **WebView2 (Windows)**: a per-user shared runtime. First-launch-of-the-day pays ~150 ms to spin up the Chromium broker + GPU process. Subsequent launches reuse the runtime broker.
- **WKWebView (macOS)**: cheapest. The process is forked from a system-cached image; cold-start is dominated by your dyld load.
- **WebKitGTK (Linux)**: most expensive and most variable. Distro-dependent JIT settings, GTK theme load, and X11/Wayland handshake all add latency.

To minimize perceived startup, render an inline HTML splash with critical CSS embedded *before* your main bundle hydrates. Tauri's `asset` protocol streams frontend assets directly from the binary — there is no HTTP server overhead.

---

## 2. IPC Bridge Optimization

### 2.1 Why IPC dominates

In any WebView-based runtime, the JS-to-native boundary is a serialization wall. Every `invoke` call:

1. Serializes JS arguments to JSON (V8 → string).
2. Posts a message via `window.chrome.webview.postMessage` (Win) / `webkit.messageHandlers` (mac/Linux).
3. Tauri parses the JSON, deserializes via `serde` to your Rust types.
4. Your handler runs.
5. Result re-serialized to JSON, posted back, parsed by JS.

Two crossings, two parses, two allocations per call. At >1 kHz call rates this becomes the bottleneck before your business logic ever does.

### 2.2 Serialization options

| Format     | Encoding       | Speed   | Size       | JS-readable | Use case |
|------------|----------------|---------|------------|-------------|----------|
| serde_json | text           | slow    | large      | yes         | Default Tauri IPC |
| bincode    | binary         | fast    | small      | no          | Rust↔Rust, internal IPC, disk |
| postcard   | binary, no_std | fastest | smallest   | no          | Embedded, raw payloads |
| rkyv       | zero-copy      | instant | medium     | no          | Mmap, large persistent structures |
| MessagePack| binary         | medium  | small      | with lib    | When you need JS interop without JSON cost |

For Tauri commands whose return type is consumed by JS, `serde_json` is the default and there is no avoiding it for the JSON-shaped path. The escape hatches are described below.

### 2.3 Tauri 2: raw `ArrayBuffer` payloads

Tauri 2 introduced first-class `Vec<u8>` and `tauri::ipc::Response` raw byte responses. The frontend receives an `ArrayBuffer` directly, with zero JSON parsing:

```rust
use tauri::ipc::Response;

#[tauri::command]
fn read_image(path: String) -> Response {
    let bytes = std::fs::read(&path).unwrap_or_default();
    Response::new(bytes)
}
```

```ts
import { invoke } from '@tauri-apps/api/core';

const buf = await invoke<ArrayBuffer>('read_image', { path: '/tmp/x.png' });
const blob = new Blob([buf], { type: 'image/png' });
```

This is 10–50× faster than JSON-encoding a base64 string for binary blobs. Use it for: images, audio frames, protobuf payloads, compressed JSON (decompress in JS via `DecompressionStream`).

### 2.4 Typed `Channel<T>` streaming

For one-shot request/response, `invoke` is fine. For progressive results (file watch, log tail, training progress), use `Channel<T>`:

```rust
use tauri::ipc::Channel;
use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
enum DownloadEvent<'a> {
    Started { url: &'a str, total: u64 },
    Progress { downloaded: u64 },
    Finished,
}

#[tauri::command]
async fn download(url: String, on_event: Channel<DownloadEvent<'_>>) -> Result<(), String> {
    on_event.send(DownloadEvent::Started { url: &url, total: 1024 * 1024 })
        .map_err(|e| e.to_string())?;
    // ... stream chunks ...
    on_event.send(DownloadEvent::Progress { downloaded: 4096 }).ok();
    on_event.send(DownloadEvent::Finished).ok();
    Ok(())
}
```

```ts
import { Channel, invoke } from '@tauri-apps/api/core';

const ch = new Channel<{ event: string; data: any }>();
ch.onmessage = (msg) => console.log(msg.event, msg.data);
await invoke('download', { url: '...', onEvent: ch });
```

Channels avoid the cost of registering global event listeners (`emit`/`listen`) and route directly to a single JS callback. They are the right primitive for "subscribe to one stream from one command."

### 2.5 Custom URI protocol streaming

For *truly* large payloads (gigabyte-class files, video), register a custom protocol handler. The browser's network stack will stream the response, supporting `Range` requests and chunked transfer:

```rust
tauri::Builder::default()
    .register_uri_scheme_protocol("data", |_app, request| {
        let path = request.uri().path().trim_start_matches('/');
        let body = std::fs::read(path).unwrap_or_default();
        tauri::http::Response::builder()
            .header("Content-Type", "application/octet-stream")
            .body(body)
            .unwrap()
    })
```

Frontend uses it like any URL: `<video src="data://localhost/path/to/movie.mp4">`. The WebView handles backpressure and partial loading.

### 2.6 App-level patterns

- **Batch**: instead of 100 `invoke('get_item', { id })` calls, send `invoke('get_items', { ids: [...] })`. Round-trip latency dominates over payload size at small N.
- **Push, don't poll**: emit from Rust on state change rather than letting JS `setInterval` poll.
- **Send bytes not JSON**: use `Vec<u8>` and decode in JS.
- **Debounce chatter at the boundary**: a `requestAnimationFrame`-keyed queue on the JS side, draining via a single batched `invoke`, is almost always faster than per-event invokes.
- **Hold state in Rust, mirror summaries in JS**: the WebView is a view, not a database.

---

## 3. Native Rendering vs WebView

### 3.1 The three WebViews

| Engine      | Memory baseline (empty window) | Cold-start | Standards conformance | Fingerprint |
|-------------|--------------------------------|------------|------------------------|-------------|
| WebView2    | 60–110 MB                      | 80–180 ms  | Excellent (Chromium)   | Edge        |
| WKWebView   | 40–80 MB                       | 40–90 ms   | Excellent (Safari)     | Safari      |
| WebKitGTK   | 80–140 MB                      | 120–300 ms | Good but lagging       | Varies      |

The painful truth on Linux is that WebKitGTK's version varies across distros. Ubuntu 22.04 ships 2.40, Arch tracks bleeding edge, RHEL 8 still ships 2.28. Features like `:has()`, container queries, and certain `Intl` APIs may or may not be available. Test matrix is real.

Per-engine quirks that bite:

- WKWebView's `localStorage` quota is more aggressive than Chromium.
- WebKitGTK's hardware acceleration depends on libepoxy/Mesa and can fall back to software rendering silently.
- WebView2's GPU process can race with the host on shutdown, leaking processes if you don't `Drop` the app handle cleanly.

### 3.2 Why teams escape the WebView

Reasons to migrate off:

1. **Consistency**: pixel-identical UI on all three OSes is impossible with three different rendering engines.
2. **Memory**: 60 MB baseline is unavoidable when you want a 5 MB total RAM footprint.
3. **Startup**: cannot get below the WebView cold-start floor.
4. **Animation jank**: JS event-loop coupling to the compositor.

### 3.3 Native renderer landscape

| Project       | Renderer    | Layout            | Language | Notes |
|---------------|-------------|-------------------|----------|-------|
| Slint         | Skia / SW   | Custom DSL        | Rust/C++ | Embedded-first, MCU-capable |
| Dioxus + Blitz| wgpu + Vello| Servo's Stylo CSS | Rust     | React-like, real CSS subset |
| Makepad       | wgpu        | Custom Live DSL   | Rust     | DAW-grade, JIT-compiled shaders |
| egui          | wgpu/glow   | Immediate-mode    | Rust     | Tools, debug UIs |
| Iced          | wgpu        | Elm-arch          | Rust     | Application-grade, growing ecosystem |
| Flutter       | Skia/Impeller| Widget tree      | Dart     | Mature, large runtime |

The trend across these: ditch the DOM, render with `wgpu` or Skia directly, ship one rendering pipeline that looks identical everywhere. The cost is rebuilding the web platform's accessibility, text input, IME, and HTML/CSS richness from scratch.

---

## 4. Per-Language Role Split

A pragmatic custom runtime ends up polyglot. Each language earns its slot by being uniquely good at it.

### 4.1 Rust — the host

The systems layer. Memory safety without GC, zero-cost abstractions, mature async (`tokio`). Owns:

- Process lifecycle and the WebView bridge.
- IPC dispatch and serialization.
- All hot paths: compression, hashing, parsers.
- FFI orchestration: calls into C, Obj-C, and JNI.

### 4.2 C / C++ — the OS surface

Decades of OS APIs (Win32, POSIX, X11, Wayland, CoreFoundation) are C. Most graphics drivers (Vulkan, OpenGL, Metal indirectly via MoltenVK) expose C ABIs. Use `bindgen` or hand-written `extern "C"` blocks. C++ shows up in third-party SDKs (Skia, V8, ICU). `cxx` and `autocxx` tame the interop pain.

### 4.3 Swift / Obj-C — Apple platforms

AppKit, UIKit, AVFoundation, Metal Performance Shaders — all idiomatically Swift/Obj-C. Tauri 2's mobile plugin system ships native Swift code that the Rust host calls via auto-generated bindings. There is no shortcut here: a system Save Panel must be raised by an `NSSavePanel` instance running on the main thread of the AppKit application.

### 4.4 Kotlin / Java — Android

JNI is the only way into the Android framework. Tauri 2 plugins on Android compile to AAR libraries with Kotlin entry points and Rust JNI bindings via the `jni` crate. Background services, intents, content providers — all force you through Kotlin.

### 4.5 Zig — the build tool and cross-compiler

`zig cc` is the most reliable cross-compiler available — it bundles a hermetic libc (musl, glibc fragments, MSVC headers, Apple SDK shims) and resolves linker pain that has plagued cross-compilation for decades. Used as a Cargo `linker` (`CARGO_TARGET_*_LINKER=zig`), it produces reproducible cross-builds. Zig's `comptime` is also a tempting target for build-time code generation when Rust macros run out of expressiveness.

### 4.6 WASM — the plugin sandbox

For user-provided plugins (think: a Figma-style extension store), WASM is the only sane sandboxed target. `wasmtime` or `wasmer` embeds in the Rust host. WIT-based component model gives you ABI stability across guest languages.

### 4.7 JS / TS — the UI

Despite all the native renderer hype, HTML/CSS/JS remains the fastest way to author and iterate UI. TypeScript provides type safety; Vite/esbuild gives sub-second HMR. The DOM is a flawed but well-understood UI tree. Use it for what it is good at: dense, accessible, themable layouts.

---

## 5. Memory & Threading

### 5.1 Predictability without GC

Rust's deterministic drop semantics matter more for desktop apps than for servers. A GC pause in the middle of a frame is jank; a `Vec::drop` is bounded and predictable. There are no STW pauses.

### 5.2 Tokio runtime tuning

Tauri uses `tokio` under the hood (`tauri::async_runtime`). The default multi-threaded runtime spawns `num_cpus::get()` workers. For a desktop app with a single user, this is overkill:

```rust
use tauri::async_runtime;

fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(8)
        .enable_all()
        .build()
        .unwrap();
    async_runtime::set(rt.handle().clone());

    tauri::Builder::default()
        // ...
        .run(tauri::generate_context!())
        .unwrap();
}
```

Two worker threads cover most desktop workloads (UI command dispatch + one background pipeline). `max_blocking_threads` matters when you `spawn_blocking` for filesystem walks or sync DB calls.

### 5.3 Single vs multi-threaded UI

The WebView event loop is single-threaded by OS contract. Anything `Window`-touching must run on the main thread. Tauri exposes `app.run_on_main_thread(|| { ... })` for this. The pattern:

- Main thread: WebView, window management, menu/tray events.
- Tokio workers: command handlers, network, disk.
- Dedicated threads: long-running CPU pipelines (use `rayon` for data-parallel CPU work, not Tokio).

### 5.4 Work-stealing schedulers

Tokio's work-stealing scheduler shines when tasks are heterogeneous and short. For data-parallel CPU work, Rayon's work-stealing is better tuned (no async overhead, panic propagation, scoped threads). Mixing them is fine — `tokio::task::spawn_blocking(|| rayon_par_iter())` is idiomatic.

### 5.5 Async I/O amortization

The fixed cost of an `await` point (state machine transition, waker registration) is non-zero. For very small I/O (1-byte reads), sync code is faster. Batch your I/O — read a 64 KB chunk, parse from memory, then `await` the next chunk.

### 5.6 Arena allocators

`bumpalo` is the canonical Rust bump allocator. Use it for parser ASTs, request-scoped allocations, and any "many short-lived allocations, freed together" pattern:

```rust
use bumpalo::Bump;

fn parse(input: &str) -> usize {
    let bump = Bump::new();
    let nodes = bumpalo::collections::Vec::new_in(&bump);
    // ... allocate freely from `bump`, no individual frees ...
    nodes.len()
} // entire bump dropped here, single deallocation
```

For per-frame UI work, a thread-local `Bump` reset each frame eliminates allocator pressure.

---

## 6. Concrete Optimization Patterns

### 6.1 Command batching

Wrap chatty APIs:

```rust
#[tauri::command]
fn batch(ops: Vec<Op>) -> Vec<OpResult> {
    ops.into_iter().map(|op| dispatch(op)).collect()
}
```

JS side debounces with `requestIdleCallback` or a `Promise.resolve()` microtask drain.

### 6.2 List virtualization

Render only visible rows. `@tanstack/virtual`, `react-window`, or hand-rolled with `IntersectionObserver`. A 100k-row table at 60 fps is trivial when only ~30 DOM nodes exist at a time.

### 6.3 Pre-rendering

Run the frontend through Vite's SSR or a custom prerender to inline the initial HTML into `index.html`. The WebView paints the first frame before the JS bundle parses.

### 6.4 Embedded asset compression

Tauri's `compression` feature gates Brotli compression of bundled assets. Enable it; `tauri-plugin-fs` and the embedded resource resolver decompress lazily. Brotli at level 11 vs zstd at level 22:

| Codec | Compression ratio | Decompression speed |
|-------|-------------------|---------------------|
| brotli-11 | best for text   | medium |
| zstd-22   | near-best       | fastest |
| gzip-9    | worst of three  | slow   |

For text assets (JS, CSS, HTML), brotli wins. For mixed/binary, zstd is a better default.

### 6.5 Code splitting

Vite/Rollup with dynamic `import()` per route. The WebView parser only sees the critical chunk on first paint; secondary routes load on demand.

### 6.6 AOT frontend compilation

For truly static UIs, consider Solid.js (compiled reactivity, no virtual DOM) or Svelte (compile-time reactivity). Both eliminate framework runtime overhead — Solid's compiled output is closer to hand-written DOM code than to a "framework."

### 6.7 V8 snapshots and Deno isolates

If your runtime embeds JS *outside* the WebView (for plugins, scripting, or a worker pool), V8 snapshots boot a JS context in <5 ms versus 50–100 ms cold. Deno's `deno_core` exposes snapshot APIs cleanly. The `rusty_v8` crate is the lower-level option.

### 6.8 Render throttling and debouncing

Coalesce rapid events at the boundary:

```ts
let pending: Update[] = [];
let scheduled = false;
function queue(update: Update) {
  pending.push(update);
  if (!scheduled) {
    scheduled = true;
    requestAnimationFrame(() => {
      invoke('apply_updates', { updates: pending });
      pending = [];
      scheduled = false;
    });
  }
}
```

One `invoke` per animation frame, not per event.

---

## 7. Comparative Table

Numbers below are realistic ranges from public benchmarks (Tauri docs, Electron's own perf docs, the Slint and Dioxus benchmark suites, community measurements). They are order-of-magnitude indicators, not lab-precise.

| Runtime  | Cold start (ms) | Idle RAM (MB) | Min binary (MB) | Render path             | Language stack            |
|----------|-----------------|----------------|------------------|--------------------------|----------------------------|
| Tauri 2  | 200–500         | 80–180         | 3–10             | OS WebView (Chromium/WK) | Rust + JS/TS              |
| Electron | 600–1500        | 200–500        | 80–150           | Bundled Chromium         | Node.js + JS/TS           |
| Wails 2  | 250–600         | 90–200         | 8–20             | OS WebView               | Go + JS/TS                |
| Slint    | 30–120          | 15–40          | 2–6              | Skia or software         | Rust/C++ + Slint DSL      |
| Dioxus (desktop, WebView) | 200–500 | 80–180 | 6–15        | OS WebView               | Rust + RSX                |
| Dioxus + Blitz | 80–250    | 30–80          | 6–12             | wgpu + Stylo             | Rust + RSX                |
| Flutter (desktop) | 300–800 | 80–200       | 25–50            | Skia / Impeller          | Dart + C++ engine         |

Caveats: "cold start" depends heavily on first-launch-of-the-day vs warm cache. Electron's larger startup is partly the V8 + Node initialization, not just Chromium. Slint's tiny footprint assumes the software renderer; the Skia path adds ~2 MB.

---

## 8. References

### Tauri core

- Tauri documentation hub: https://tauri.app/
- Tauri 2 IPC guide: https://tauri.app/develop/calling-rust/
- Tauri 2 Channels (typed streaming IPC): https://tauri.app/develop/calling-frontend/#channels
- Custom URI scheme protocols: https://tauri.app/develop/calling-rust/#custom-protocols
- Bundle size optimization guide: https://tauri.app/concept/size/
- Tauri GitHub repo: https://github.com/tauri-apps/tauri
- WRY (Tauri's WebView abstraction): https://github.com/tauri-apps/wry
- TAO (Tauri's window/event loop): https://github.com/tauri-apps/tao

### Rust optimization

- The Rust Performance Book: https://nnethercote.github.io/perf-book/
- `min-sized-rust`: https://github.com/johnthagen/min-sized-rust
- `cargo-bloat`: https://github.com/RazrFalcon/cargo-bloat
- `bloaty` (Google): https://github.com/google/bloaty
- Rust LTO documentation: https://doc.rust-lang.org/cargo/reference/profiles.html#lto

### Serialization

- `serde_json`: https://github.com/serde-rs/json
- `bincode`: https://github.com/bincode-org/bincode
- `postcard`: https://github.com/jamesmunns/postcard
- `rkyv` (zero-copy): https://rkyv.org/
- Serialization benchmark suite: https://github.com/djkoloski/rust_serialization_benchmark

### WebView platforms

- Microsoft WebView2: https://learn.microsoft.com/en-us/microsoft-edge/webview2/
- Apple WKWebView: https://developer.apple.com/documentation/webkit/wkwebview
- WebKitGTK: https://webkitgtk.org/

### Native renderers

- Slint: https://slint.dev/ — https://github.com/slint-ui/slint
- Dioxus: https://dioxuslabs.com/ — Blitz: https://github.com/DioxusLabs/blitz
- Makepad: https://makepad.dev/ — https://github.com/makepad/makepad
- egui: https://github.com/emilk/egui
- Iced: https://iced.rs/
- Flutter desktop: https://docs.flutter.dev/platform-integration/desktop

### Async runtime

- Tokio docs: https://tokio.rs/
- Rayon: https://github.com/rayon-rs/rayon
- `bumpalo`: https://github.com/fitzgen/bumpalo

### Cross-compilation

- `zig cc` as a cross-compiler: https://andrewkelley.me/post/zig-cc-powerful-drop-in-replacement-gcc-clang.html
- `cargo-zigbuild`: https://github.com/rust-cross/cargo-zigbuild

### Sandboxed plugins

- Wasmtime: https://wasmtime.dev/
- Wasmer: https://wasmer.io/
- WebAssembly Component Model: https://component-model.bytecodealliance.org/

### Comparative benchmarks

- Tauri vs Electron benchmarks (official): https://tauri.app/concept/architecture/
- Electron performance docs: https://www.electronjs.org/docs/latest/tutorial/performance
- Slint benchmark suite: https://github.com/slint-ui/slint/tree/master/examples

### Background reading

- "Why Discord is switching from Go to Rust": https://discord.com/blog/why-discord-is-switching-from-go-to-rust
- V8 startup snapshots: https://v8.dev/blog/custom-startup-snapshots

---

End of document.
