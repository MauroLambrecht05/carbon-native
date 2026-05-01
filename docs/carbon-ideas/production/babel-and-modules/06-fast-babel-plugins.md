# 06 — Making the DSL Plugin Itself Fast

## Problem

The Babel ecosystem has the same speed problem at JS scale that Carbon has at framework scale. The DSL plugin is itself a Babel plugin today. What does it look like in each fast-plugin world, and how should Carbon's *own* DSL plugin be authored?

## Options for fast Babel-equivalent plugins

### A. SWC plugin (WASM, Rust)

- Author in Rust, compile to `wasm32-wasi`, distribute as `.wasm` consumed by SWC's plugin runner.
- Speed: native-class (~25× Babel), inside a host that is itself ~20× Babel. Net pipeline ~25× a same-shape Babel pipeline.
- Stability: improving; pin `swc_core` strictly.
- Tooling: `swc-plugin` template (`cargo new --lib`, add `swc_core` with `plugin_transform` feature, `wasm-pack build` or `cargo build --target wasm32-wasi`).

### B. Oxc plugin (Rust, in-tree or via forthcoming plugin API)

- Author in Rust; either upstream into `oxc_transformer` or wait for the JS plugin API to stabilize.
- Speed: best-of-class.
- Stability: API still moving as of training cutoff; not safe to commit a plugin to an unstable surface.
- Verdict: track but don't bet on yet.

### C. Stay on Babel, JIT-compile via `swc-plugin-from-babel`

- Hypothetical adapter that consumes a Babel plugin and runs its visitors against an SWC AST. Limited to plugins that touch only the AST shape both tools agree on (most pure-syntax ESTree-flavored plugins). Carbon's DSL plugin uses semantically rich rewrites (`native fn` lowering involves scope analysis, signal tracking) — these are *not* in the safe subset.
- Verdict: unsuitable for Carbon's DSL; useful for simpler community plugins.

### D. Author in Rust as a Carbon-specific transform, embedded directly

- Skip the third-party plugin protocol; the DSL is Carbon's, not a generic Babel concern. Build the transform into Carbon's pipeline as a first-class pass.
- Speed: maximum (no plugin-protocol marshaling).
- Stability: Carbon owns it.
- Cost: doesn't help any *other* Babel/SWC user with the DSL — but no one else needs it.
- **Verdict: this is the right answer for the DSL specifically.**

## What Carbon's own DSL plugin should look like in each ecosystem

| Ecosystem | DSL plugin shape | Distribution |
|---|---|---|
| **Babel (today)** | `@carbon/babel-plugin-dsl` — JS visitors with `path.replaceWith` | npm |
| **SWC plugin tier** | A `swc_core::plugin_transform` Rust crate compiled to WASM | npm package (`@carbon/swc-plugin-dsl`) — but Carbon is the only consumer; not great fit |
| **Oxc plugin tier** | Wait for stable API | n/a yet |
| **Carbon-native (v2.0)** | `carbon-dsl-transform` Rust crate, embedded directly into Carbon's host; also published as `napi-rs` for Node-tool interop and as WASM for browser playgrounds | crates.io (Rust) + npm (napi-rs prebuilds + WASM fallback) |

### Why Carbon-native, not SWC plugin

The SWC-plugin route requires:
1. Versioning the plugin to an external host's ABI (`swc_core` major bumps).
2. Marshaling the AST through a plugin boundary every call (~5 µs overhead, fine but unnecessary).
3. Conforming to SWC's visitor types when Carbon's transform wants different ones.

When Carbon is itself the host (the `carbon dev` daemon embedding `swc_core`), the DSL transform can run *as a Rust function call* on SWC's `Program` AST without any plugin protocol. This is how Rspack embeds its TS strip — no plugin layer for first-party transforms.

### The interop path

- Publish `@carbon/dsl-transform` to npm (napi-rs prebuilds + WASM).
- Other tools (Vite, Rspack, esbuild) that want to support Carbon's DSL can `require('@carbon/dsl-transform')` and call its single exported function.
- Babel users get `@carbon/babel-plugin-dsl` (a thin shim that calls the same Rust core via napi-rs).
- One Rust implementation, three distribution surfaces.

## A practical Carbon-DSL Rust skeleton

```rust
// crates/carbon-dsl-transform/src/lib.rs
use swc_core::ecma::ast::Program;
use swc_core::ecma::visit::{VisitMut, VisitMutWith};

pub struct DslTransform { /* state: signal counter, scope, asset list, ... */ }

impl VisitMut for DslTransform {
    fn visit_mut_function_decl(&mut self, n: &mut FunctionDecl) {
        if has_native_modifier(&n.function) { lower_native_fn(n, self); }
        n.visit_mut_children_with(self);
    }
    fn visit_mut_call_expr(&mut self, n: &mut CallExpr) {
        if is_draw_block(n) { lower_draw(n, self); }
        if is_on_handler(n) { lower_on(n, self); }
        n.visit_mut_children_with(self);
    }
    // ... one method per DSL construct
}

pub fn transform(program: &mut Program, opts: &DslOptions) -> DslDiagnostics {
    let mut t = DslTransform::new(opts);
    program.visit_mut_with(&mut t);
    t.into_diagnostics()
}
```

This is what the v2 plugin looks like. It is one file's outline; the actual port is 1500–3000 LOC of Rust depending on the DSL surface.

## JIT-compilation for community Babel plugins

For *community* plugins that ride alongside the DSL — formatters, linters, custom-transformers — Carbon should:

1. Document the SWC plugin path as preferred (rust + WASM).
2. Continue accepting `@babel/plugin-*` in `babel-preset-char` for backward compatibility, running them through a Babel sidecar pipeline that fires *after* the native DSL pass. This keeps the door open for the long tail of npm Babel plugins without dragging the DSL pass back into Babel.
3. When `swc-plugin-from-babel`-style adapters mature, plumb them in as an optional fast path — a community plugin that opts in gets ~20× speedup automatically.

## Recommended direction

- **DSL plugin v2: Carbon-native Rust, embedded in the host, also published as `@carbon/dsl-transform` for Node-tool interop.**
- **Community plugins: SWC-plugin format preferred, Babel format accepted via a sidecar.**
- **Don't ship the DSL as an SWC plugin** — it's Carbon's first-party transform; first-party transforms get to be functions, not plugins.

## Open questions

- Do we need a Babel-shaped JS API at all post-v2? Probably yes, as a thin wrapper, to let users prototype DSL extensions in JS before contributing them to the Rust core.
- What's the upgrade path for users currently authoring Babel plugins *against* Carbon's DSL output? The published `@carbon/dsl-transform` keeps that working.

## Effort sizing

Already covered in `02` (~10 dev-weeks for the Rust port). Adding the napi-rs and WASM publish targets atop the core: 1 additional dev-week. The babel-shaped JS shim: 2 dev-days.
