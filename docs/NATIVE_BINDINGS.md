# Native bindings in carbon — what's possible, what isn't

A user installs an npm package. Sometimes that package is pure JS. Sometimes it includes native code. Different things work in different ways depending on which carbon backend is running the app and which JS engine is involved. This doc lays out the full picture so we can make consistent decisions.

## TL;DR

| Thing | mini (QuickJS) | webview2 (Edge) | term (QuickJS) | bun build pipeline |
|---|---|---|---|---|
| Pure-JS npm packages (no native deps) | ✅ works | ✅ works | ✅ works | ✅ works |
| npm packages with `.node` files (N-API) | ❌ | ❌ in-page; ✅ via shell.ts IPC | ❌ | ✅ |
| npm packages with WASM | ✅ if pure WASM | ✅ | ✅ | ✅ |
| `bun:ffi` (load a .dll/.so/.dylib at runtime from JS) | ❌ | ❌ | ❌ | ✅ |
| **Carbon-native modules** (Rust crate exposed to JS via rquickjs) | ✅ — this is our pattern | ✅ in shell.ts | ✅ | n/a |

The user-facing recipe: **if you need native code in your carbon app, you write a Rust crate and expose it via rquickjs's class-binding macros.** Same pattern `carbon-fast-math`, `carbon-audio`, `carbon-image` already use. We do not load `.node` files. We do not run `bun:ffi` from inside QuickJS.

## Why `.node` files don't work in mini / term

`.node` files are dynamic libraries (`.dll`/`.so`/`.dylib` with a different extension) that implement Node's [N-API](https://nodejs.org/api/n-api.html) ABI. N-API is a stable C interface for native modules to call into the JS engine — but it's specifically tied to Node's V8 architecture. The functions an N-API module imports (`napi_create_string_utf8`, `napi_call_function`, etc.) are implemented in Node by calling into V8.

**QuickJS is not V8.** It has a completely different value representation (NaN-boxed `JSValue` vs V8's pointer-tagged `Value`), different GC model (reference-counted with cycle collector vs generational mark-sweep), and a different C API. There's no N-API-shaped surface in QuickJS by default.

Implementing N-API on QuickJS is *technically* possible — partial implementations exist (e.g., [txiki.js](https://github.com/saghul/txiki.js) ships `node:` compat for some modules). But:

- It's a multi-month port to do completely
- Each Node release adds new N-API methods we'd have to track
- It pulls in the entire Node compatibility surface (process, fs, path, …) along the way
- Native modules expect Node's runtime (event loop, fs, net), not just the JS API

**Verdict: not worth it for carbon.** If you need a specific native module, port the underlying functionality as a Rust crate exposed through our pattern. You write less code than the N-API port would have cost.

## Why `bun:ffi` doesn't work *inside* QuickJS

`bun:ffi` is a bun-runtime feature for loading native libraries from JS. You call it like:

```ts
import { dlopen, FFIType } from "bun:ffi";
const { symbols } = dlopen("./libfoo.so", { add: { args: ["i32", "i32"], returns: "i32" } });
```

This works *only* in code running inside the bun runtime. carbon-mini and carbon-term don't use bun at runtime — they use rquickjs (a small embedded QuickJS runtime in Rust). The bundled JS that runs inside QuickJS doesn't have access to `bun:ffi` because there is no bun runtime there.

**`bun:ffi` does work during the build pipeline** — bun is what runs `Bun.build`, our Babel pipeline, etc. So a build-time tool that needs FFI (e.g., a custom code generator that links against a C library) can use `bun:ffi`. The output bundle that lands in QuickJS still can't.

If we ever ship a "carbon-bun" backend that uses bun as the runtime instead of QuickJS (basically: ditch the small runtime, use bun's full surface), `bun:ffi` would work there. That's a different product trade-off (bigger binary, browser-grade JS perf, bun's full Web API surface). Not on the roadmap.

## What the rquickjs Class binding pattern actually is

The carbon-native answer to "I want native code accessible from JS" is to write a Rust module that registers a class on the QuickJS context. The `rquickjs::Class` macro does the binding mechanics for you:

```rust
use rquickjs::{class::Trace, Class, Ctx, JsLifetime, Result};

#[rquickjs::class]
#[derive(Trace, JsLifetime)]
pub struct FastVector3 {
    x: f32,
    y: f32,
    z: f32,
}

#[rquickjs::methods]
impl FastVector3 {
    #[qjs(constructor)]
    pub fn new(x: f32, y: f32, z: f32) -> Self { Self { x, y, z } }

    pub fn length(&self) -> f32 { (self.x * self.x + self.y * self.y + self.z * self.z).sqrt() }

    pub fn add(&mut self, other: &FastVector3) {
        self.x += other.x;
        self.y += other.y;
        self.z += other.z;
    }
}

pub fn register(ctx: &Ctx) -> Result<()> {
    Class::<FastVector3>::register(ctx)?;
    let g = ctx.globals();
    g.set("Vector3", Class::<FastVector3>::create_constructor(ctx)?)?;
    Ok(())
}
```

JS-side:
```js
const v = new Vector3(1, 2, 3);
v.add(new Vector3(0, 1, 0));
console.log(v.length()); // calls into Rust
```

This is what `carbon-fast-math`, `carbon-audio`, `carbon-image`, `carbon-three-renderer`, etc. all do. It's our universal answer to "native module needed".

### What this gives you

- **Full Rust ecosystem.** Use any Rust crate inside your binding. cpal, image, wgpu, symphonia, ffmpeg-next, anything.
- **Zero IPC overhead.** The class methods are direct function calls; rquickjs handles the value marshaling. ~200–500 ns per call.
- **Type safety.** Rust's type system prevents most ABI bugs that haunt N-API.
- **Thread safety.** rquickjs's `JsLifetime` and `Trace` derives ensure no aliasing across the JS↔Rust boundary.
- **Small binary cost.** A typical binding adds 50–500 KB depending on the crate it wraps.

### What it doesn't give you

- **You can't load a third-party `.node` file.** If a Node native module exists for what you need, you'd have to reimplement (or wrap a Rust crate that does the same thing).
- **Build-time integration only.** Bindings are compiled into the runtime binary; you can't `npm install` a binding at runtime. (You can ship them as separate dynamic libs and load them, but we haven't built that surface.)

## What about WASM?

Pure-WASM npm packages (everything is in a `.wasm` file, no `.node` glue) work fine. The bundle pipeline includes the `.wasm` as a static asset, and at runtime QuickJS (via rquickjs's `WebAssembly` binding, if enabled) can instantiate it. Performance is meaningfully slower than native Rust bindings (no JIT in QuickJS-bound WASM execution) but for non-hot-path needs it's a viable option.

If a user ships a WASM-based npm package that handles their native code (e.g., `@swc/wasm`, `pdfjs-dist`'s WASM build), it works without us doing anything special.

We have not yet enabled the `WebAssembly` global in mini's QuickJS context — would need a one-line opt-in. Worth doing when a real use case shows up.

## webview2 backend is different

In carbon-webview2, the user code runs in Chromium's V8 inside the WebView. There:

- Native `.node` modules still don't work (no Node in the WebView either)
- The full browser API works (DOM, fetch, Web Audio, WebGL, WebGPU, etc.)
- For native code: the user writes a `shell.ts` that runs in carbon-runtime's QuickJS host, exposes RPC functions over the wry IPC channel, and the UI code calls them via `invoke('functionName', args)`
- The shell.ts side can use any rquickjs binding — same Rust-crate pattern, just dispatched via IPC instead of direct call

So in webview2:
- UI code: pure JS / DOM-based, runs in V8
- Heavy native: Rust crate exposed via shell.ts, called via IPC
- Light native (e.g., utility math): no need — just use V8

## Recommendations

| User goal | What to do |
|---|---|
| "I want lodash, date-fns, three.js, etc." | `bun install <name>`, the bundler handles it. Works everywhere if it's pure JS. |
| "I need a native image decoder" | Use `carbon-image` (we ship it). |
| "I need audio playback" | Use `carbon-audio` (we ship it). |
| "I need ML inference / `onnxruntime`" | Write a `carbon-onnx` crate wrapping `ort` (Rust ONNX bindings); register via the rquickjs pattern. |
| "I need a SQLite database" | Same — wrap `rusqlite` as `carbon-sql`. (Already pattern-matched by `carbon-fast-math`.) |
| "I need to call a `.node` package" | Find a Rust equivalent and write a binding for it. There's almost always one (sharp ↔ image+resize, better-sqlite3 ↔ rusqlite, bcrypt ↔ bcrypt-rs, etc.). |
| "I need browser-only capabilities (DOM, WebGL via three.js's default WebGLRenderer, WebRTC)" | Use the `webview2` backend instead of `mini`. |
| "I'm willing to pay binary size for full Node compat" | Not currently supported. Would need a "carbon-bun" backend that swaps QuickJS for bun. |

## Concrete next steps if we want to ease native-module adoption

1. **Enable WebAssembly in mini's QuickJS context.** One-line change, opens the door to WASM-backed npm packages.
2. **Document the carbon-X pattern.** A guide page showing how to take a Rust crate and expose it via the rquickjs Class macro. Walk through one example end-to-end.
3. **Catalog of carbon-X crates we've shipped.** As the ecosystem grows, a registry lets users grep instead of asking. (Today: carbon-fast-math, carbon-audio, carbon-image, carbon-three-renderer; more coming.)
4. **Optional: build-time inspector.** A bundle-time check that warns when a user's `import` resolves to a package containing `.node` files; tells them which carbon-X to use instead, or how to write their own.

None of this is urgent — the pattern works today. These are quality-of-life improvements when more apps start landing.

## See also

- `ARCHITECTURE_RULES.md` — Layer 2 vs Layer 3, the rquickjs Class pattern
- `PLUGIN_AUTHOR_GUIDE.md` — turning a Rust crate into a Layer 2 plugin
- `PLUGIN_LOADER.md` — how the resulting `.dll` gets loaded at runtime
- `PLUGIN_MARKETPLACE.md` — how a plugin reaches the user's machine
