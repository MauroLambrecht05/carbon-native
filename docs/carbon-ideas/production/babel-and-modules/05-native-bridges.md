# 05 — Native Bridges: napi-rs and WASM-via-npm

## Problem

Plugin authors want native performance. Carbon wants the npm distribution surface. The bridge between these is the most leveraged design question in the plugin program: get it right and Rust + Node merge into one ecosystem; get it wrong and authors pick sides.

## 3. Native add-ons in Node packages

Today's Node native-addon landscape:

- **`node-gyp`** — original C/C++ build tool. Requires Python, a C compiler, often Visual Studio Build Tools on Windows. Build-from-source is the default; users hit "gyp ERR!" frequently. *Not viable as Carbon's primary path.*
- **`prebuild-install`** — fetches prebuilt binaries from GitHub Releases or a CDN, falls back to source build. Mature; used by `better-sqlite3`, `sharp`, `node-sass` (RIP).
- **`node-pre-gyp`** — older, similar idea, more boilerplate.
- **`prebuildify`** — bundles prebuilds *inside* the npm tarball (one tarball per platform via npm `os` + `cpu` filters, or one big tarball with all). Used by `leveldown`, `secp256k1`. Fast install, no network round trip.
- **`@napi-rs/cli`** — modern toolchain for Rust→Node native. Supports both download-on-install (via `optionalDependencies` per platform-package) and bundled-prebuild. *This is the path forward.*
- **`node-addon-api`** — the C++ wrapper around N-API. Largely irrelevant to Carbon; we're not shipping C++.

### Carbon's strategy for consuming native add-ons

Carbon should *consume* node packages with native add-ons — many useful libraries (`sharp` for image work, `better-sqlite3` for the cache backend, `lightningcss` for CSS) are essential. Strategy:

- **Pin to napi-rs-shaped packages where possible.** They Just Work because their per-platform binaries are separate npm packages selected by `optionalDependencies` (npm/yarn/pnpm all support this).
- **For non-napi-rs packages, prefer those using `prebuildify` or `prebuild-install`.** Both produce binaries downloadable without a C toolchain.
- **Refuse to support `node-gyp`-from-source as a fallback in `carbon dev`.** Print a clear error directing users to a prebuilt fork or a different package. Toolchain installs are out of scope for a framework.
- **For Carbon's own native plugins:** ship via `@napi-rs/cli` per-platform packages plus a WASM fallback (next section). Never require users to install Rust.

## 4. The `napi-rs` path

`napi-rs` is a Rust crate + CLI that:
- Generates N-API bindings from Rust functions annotated with `#[napi]`.
- Builds per-platform `.node` binaries.
- Publishes per-platform npm packages (e.g., `@scope/foo-darwin-arm64`, `@scope/foo-linux-x64-gnu`) as `optionalDependencies` of the parent.
- The parent package's `index.js` requires the right one based on `process.platform` and `process.arch`.

This is the path used by **SWC, Biome, lightningcss, Parcel, Rspack, @parcel/source-map, @node-rs/* (every package), @prisma/engines,** and increasingly the entire Rust-in-JS world.

### Concrete usage pattern for a Carbon plugin

```rust
// crates/carbon-plugin-thumbs/src/lib.rs
#![deny(clippy::all)]

use napi_derive::napi;
use carbon_plugin_sdk::{TransformContext, TransformResult};

#[napi]
pub fn transform(ctx: TransformContext, source: String) -> napi::Result<TransformResult> {
    // hot-path Rust code
    let out = my_transform(&ctx, &source)?;
    Ok(TransformResult { code: out.code, map: out.map })
}
```

```toml
# Cargo.toml
[lib]
crate-type = ["cdylib"]

[dependencies]
napi = { version = "2", features = ["napi6"] }
napi-derive = "2"
```

```json
// package.json (parent)
{
  "name": "@scope/carbon-plugin-thumbs",
  "main": "index.js",
  "napi": {
    "name": "carbon-plugin-thumbs",
    "triples": {
      "defaults": true,
      "additional": ["aarch64-unknown-linux-musl", "armv7-unknown-linux-gnueabihf"]
    }
  },
  "carbon": {
    "apiVersion": "1",
    "kind": "transform",
    "runtime": "native",
    "entry": "index.js"
  },
  "optionalDependencies": {
    "@scope/carbon-plugin-thumbs-darwin-arm64": "1.0.0",
    "@scope/carbon-plugin-thumbs-linux-x64-gnu": "1.0.0",
    "@scope/carbon-plugin-thumbs-win32-x64-msvc": "1.0.0"
  }
}
```

CI matrix (GitHub Actions with `napi-rs/CLI`'s `napi build --release` + `napi prepublish`) produces and publishes the per-platform packages. The parent package is published once.

### Why this collapses two ecosystems

- The author writes Rust.
- The user `npm install`s.
- The lockfile records exact versions of all per-platform packages.
- Carbon's loader sees `runtime: "native"` and `dlopen`s the resolved `.node` file — no transpile, no shim.
- The same Rust crate can *also* be published to crates.io for use in non-Node consumers (other Rust tools, other Carbon plugins).

One source of truth, two distribution channels.

### Risks

- **N-API version skew.** `napi` versions correspond to Node releases. Pin to `napi6` (Node 12+) or `napi7` (Node 14+) for broad compatibility. Carbon itself pins a Node minimum.
- **Per-platform package count.** The npm tarball for, say, `@swc/core` ships 14 sibling packages. Build matrix grows; CI minutes add up. Acceptable cost for Carbon's official plugins; for community authors, the WASM path (next) is the lower-floor alternative.
- **macOS code signing & notarization.** Required for distribution in some channels. `napi-rs` doesn't sign; the plugin author must.

## 5. WASM plugins in Node

The killer combination: **plugin compiled to WASM, distributed as a node package, run by Carbon via Wasmtime.** The node package is just a wrapper for distribution.

### Why this wins

- **One artifact, every platform.** No build matrix. No code signing. No platform-package soup.
- **Sandbox by default.** Wasmtime denies `fs`/`net` unless explicitly wired via WASI preview2 with a capability subset.
- **Cross-runtime.** The same `.wasm` runs in Carbon (Wasmtime), in browsers (for plugin previews/playgrounds), and in any other WASM-capable host. This matters for Carbon's playground/docs site.
- **Author choice.** Plugins can be authored in Rust (`wasm-bindgen` or raw `wasm32-wasi`), AssemblyScript, Zig (excellent WASM target), Go (TinyGo), or C/C++.
- **Deterministic.** A WASM binary's behavior is byte-stable across machines. Caches keyed on artifact hash are trustworthy.

### Performance

WASM compute is roughly **0.7–0.9× native** for typical plugin workloads (parsing, AST manipulation, regex). The 10–30 % overhead vs native comes from bounds-checking, indirect calls, and lack of CPU-specific intrinsics. For Carbon's plugin tier this is negligible; the gap to JS is still ~5–10×.

Wasmtime startup: first compile of a `.wasm` takes 5–50 ms depending on size; cached compilation (`Engine::precompile_module`) is ~0.5–2 ms. Carbon should precompile on `plugin add` and cache the `.cwasm` next to the `.wasm`. Subsequent loads are essentially free.

### Distribution shape

```json
// package.json
{
  "name": "@scope/carbon-plugin-foo",
  "version": "1.0.0",
  "main": "index.js",
  "files": ["dist/plugin.wasm", "index.js"],
  "carbon": {
    "apiVersion": "1",
    "kind": "transform",
    "runtime": "wasm",
    "entry": "dist/plugin.wasm"
  }
}
```

`index.js` exists only so non-Carbon Node tools can `require` the package without erroring. It can be a one-liner that throws "this is a Carbon plugin; use Carbon to load it."

### Rust + WASM authoring

```toml
# Cargo.toml
[lib]
crate-type = ["cdylib"]

[dependencies]
carbon-plugin-sdk-wasm = "1"
wit-bindgen = "0.30"   # for the component-model variant
```

Build: `cargo build --target wasm32-wasi --release` → `target/wasm32-wasi/release/carbon_plugin_foo.wasm` → `wasm-opt -O3` → `dist/plugin.wasm`.

The `carbon-plugin-sdk-wasm` crate exports the host-imported functions Carbon provides (`carbon_log`, `carbon_emit_diagnostic`, etc.) and the plugin-side function table the host calls (`transform`, `init`, `dispose`).

### Component model vs raw exports

Wasmtime supports both. The **component model** (with `wit-bindgen`) gives typed interfaces, better tooling, language-agnostic ABI. The **raw exports** model is simpler, smaller, and works on more runtimes. For Carbon v1.2, raw exports is fine; migrate to component model when Wasmtime 30+ stabilizes its component story (largely already done as of training cutoff, but ecosystem tooling lags).

### The unification

Combine napi-rs + WASM and Carbon plugins look like this:

```
@scope/carbon-plugin-foo  (one npm package)
├── package.json with carbon.runtime = "wasm" or "native"
├── dist/plugin.wasm                     (always, as fallback)
└── (if native) per-platform .node optionalDeps
```

Carbon's loader prefers the native path when available, falls back to WASM. The plugin author opts into the native build matrix only if they care about the last 20 % of speed.

## Recommended direction

- **Both runtimes from v1.2:** `runtime: "wasm"` and `runtime: "native"`, with WASM as the default recommendation and native as the speed-sensitive escalation.
- **Authoring guide ships Rust → WASM as the canonical path,** with napi-rs as the "if you need the last 20 %" step.
- **Publish a `carbon-plugin-sdk` Rust crate** that compiles to either target with a feature flag (`features = ["wasm"]` or `features = ["native"]`).

## Open questions

- Do we need to support C++/Zig WASM plugins explicitly with a SDK, or only document that the WASM ABI is stable enough for any toolchain? Probably the latter — Zig already targets `wasm32-wasi` cleanly.
- WASI preview2 vs preview1 timing — preview2 brings the component model and async; preview1 is fully shipped in Wasmtime. Start on preview1, plan migration.

## Effort sizing

Wasmtime host integration: 2 dev-weeks. napi-rs loader: 1 dev-week. SDK crate (Rust, dual-target): 2 dev-weeks. Authoring docs + sample plugin: 1 dev-week. Total: ~6 dev-weeks for the full bridge layer.
