# Top Picks by Role — A Matrix of "Which Language Wins Which Job"

This file is the cheat sheet for the rest of `suggestions/languages/`. Each row is a role inside a Tauri-like framework; each pick is the *opinionated default*, with a one-line rationale and a runner-up where one honestly competes. Read the topic files for nuance; read this file when you need the answer in 10 seconds.

---

## The matrix

| Framework role | Top pick | Runner-up | One-line rationale |
|---|---|---|---|
| **Trusted core** (IPC dispatcher, async runtime, capability arbiter) | **Rust** | — | Memory safety, Tokio/Tower/Wasmtime ecosystem, no real competitor in 2026. |
| **Native FFI shims** (windowing, native dialogs, OS keychain glue) | **Rust** | Zig | Rust if it stays in the trusted core; Zig if you want tiny binaries and `zig cc` cross-compile. |
| **Build / codegen tooling** (schema compilers, IPC bindings, IR work) | **OCaml** | Rust | OCaml finishes compiler-shaped work in a quarter what Rust takes; Rust if team doesn't tolerate two languages. |
| **Plugin scripting (in-process, end-user)** | **Lua via mlua** | Rhai | Lua wins on community + tiny runtime; Rhai wins when "no C in the runtime" is a hard constraint. |
| **Plugin sandbox (third-party, polyglot)** | **Wasm Component Model + WIT (Wasmtime)** | — | Capability-typed imports, polyglot, sub-ms cold start, no realistic alternative. |
| **Editor-shaped power-user scripting** | **Steel (Scheme)** | Lua | Steel earns the slot when users explicitly want macro-grade metaprogramming (Helix proves the case). |
| **Sync / relay backend (many websockets, fault-tolerant)** | **Elixir** | Erlang or Gleam | Elixir is the modern default; Erlang if your shop already runs it; Gleam if you need types on OTP. |
| **Auxiliary sidecar binaries** (export tools, local daemons, helpers) | **Go** | Rust | Single static binary, fast compile, decade-stable. Rust is fine but heavier for glue. |
| **Verified policy / authorisation engine** | **Dafny → Rust** | SPARK (Ada) | AWS Cedar pattern: write the evaluator in Dafny, prove soundness, transpile to Rust. |
| **Verified cryptography** | **HACL\* / EverCrypt** (via `hacl-star` Rust crate) | — | Already deployed in Firefox NSS and Linux WireGuard; do not write your own. |
| **Verified parsers** (manifest format, IPC envelope, URL handling) | **EverParse (F\*)** | — | Generates verified C/Wasm parsers from a 3D format spec; kills an entire CVE class. |
| **Trusted micro-kernel of the cap arbiter** (1–2 KLOC, FFI-linked) | **SPARK (Ada)** | Rust + Verus/Kani | SPARK if it must be proven absent of runtime errors and ACL invariants; Rust+Verus when staying mono-language matters more. |
| **GPU compute / shaders** | **WGSL** | Slang | WGSL aligns with WebGPU and `wgpu`; Slang wins for advanced rendering with autodiff and modules. |
| **CPU SIMD hot paths** (image, layout, hit-testing) | **Rust `std::simd`** | ISPC, Halide | Rust SIMD if it composes with the rest of the core; ISPC/Halide for 10× wins in dedicated kernels. |
| **Reactive state engine inside the Rust core** | **Differential Dataflow** | Rust signals (Leptos-style) | Differential Dataflow gives proven-correct incremental subscriptions; signals are simpler when graphs stay shallow. |
| **Renderer (alternative to webview)** | **Iced** | Slint or Xilem | Iced for Rust-first Elm-architecture; Slint when designer-friendly DSL + commercial support matter; Xilem for the bleeding-edge. |
| **Renderer (inside webview)** | **TypeScript + signals (Solid/Leptos-style)** | Dioxus RSX, ReScript | TS is what your team already has; Dioxus if you want Rust everywhere; ReScript for typed-ML lovers. |
| **Numerical / charting backend** (heavy compute) | **Julia (sidecar)** | Fortran via FFI | Julia in a worker process for heavy compute; FFI to Fortran libs when calling industrial kernels. |
| **In-app analytics / data-grid query language** | **DuckDB SQL embedded** | BQN/K (concept) | DuckDB is the obvious answer; APL-family is the design-lesson reservoir. |
| **Manifest / config language** (plugins, app config) | **Pkl** | CUE, Dhall | Pkl for codegen-to-Rust+TS from one source; CUE for cross-env merging; Dhall for hash-pinned imports. |
| **Theme / style DSL** (webview side) | **Tailwind / vanilla-extract** | UnoCSS | Tailwind for ubiquity; vanilla-extract when typed CSS matters and runtime cost must be zero. |
| **State-machine DSL for IPC handlers** | **XState (TS) + a Rust `statechart!` proc-macro** | P language | XState for the renderer; P (Microsoft) when you need model-checked protocols in CI. |
| **Protocol spec / model-check layer** | **Quint** | TLA+ | Quint for modern syntax + LSP + Apalache; TLA+ when you need the established literature. |
| **Documentation** | **MDX (Starlight/Nextra)** | Typst (for PDFs) | MDX for guides; Typst for reference manuals where PDF matters. |
| **Property-based testing** | **proptest (Rust) + fast-check (TS)** | Hedgehog (concept) | One PBT lib per side; Hedgehog's integrated shrinking is the design reference. |
| **Build / release** | **Nix flakes + cargo-dist + Just** | Bazel/Buck2 | Nix for hermetic builds; Bazel only if your monorepo earns it. |

---

## Five most consequential picks (sorted by blast radius)

### 1. Rust for the trusted core
Non-negotiable. Everything else in the matrix above assumes this. The decision is whether to write *more* in Rust than the core (build tooling? sidecars? alternative renderer?) or split work to languages with better fit for the role. Don't fight Rust on the trusted core; do escape Rust where ergonomics costs outweigh safety wins (build tooling → OCaml; sidecars → Go; relay backend → Elixir).

### 2. Wasm Component Model for the plugin tier
The single highest-leverage architectural choice. Wasmtime with WIT and capability-typed imports replaces "design our own plugin ABI" — a job that is impossible to get right and trivial to get catastrophically wrong. Sub-ms cold start, polyglot, capability-controlled by construction. Defer the in-process Lua tier *behind* this when plugins come from third parties; keep Lua for first-party / user-authored scripts.

### 3. Elixir (or Erlang) for the relay backend
The moment your framework grows a "many devices, never down" tier, BEAM is the cheat code. Phoenix Channels solving 2M websockets per box, supervision trees that page no one — Rust can match the throughput, not the operational story. The picks are: Elixir (default), Erlang (if you have the talent), Gleam (if you want types on OTP). Skip BEAM only if your app is strictly local-first.

### 4. Dafny + Cedar for the policy engine
The AWS pattern is the *only* production-credible answer for "verified authorisation evaluator." Write the policy semantics in Dafny, prove soundness, transpile to Rust. Embed Cedar as the surface policy language. This is the one place the framework should bring formal verification *into the build pipeline* — every other verification opportunity (HACL\* for crypto, EverParse for parsers) ships as already-verified artefacts.

### 5. Pkl (or CUE) for manifests and config
The plugin manifest format is the security-critical input that every load goes through. Make it a typed, validated, codegen'd format from day one. Pkl gives codegen to Rust + TS from one source; CUE gives cross-environment merging with constraint validation; Dhall gives hash-pinned imports for supply-chain safety. Pick one — don't ship a Turing-complete YAML-with-includes. The choice between Pkl and CUE is about authoring DX (Pkl wins) vs constraint expressiveness (CUE wins); both beat JSON Schema.

---

## What to ignore

A few common temptations the matrix deliberately steers around:

- **Do not write a custom plugin VM.** Wasmtime + ISLE-verified codegen is so far ahead of any in-house bytecode that the question is moot. Steal Michelson's discipline, ship Wasm.
- **Do not ship Move, Pact, Aiken in the framework.** They are concept-level imports — linear resources, `defcap`, total DSLs — encoded as Rust types and manifest schemas. The languages themselves don't belong in a desktop framework.
- **Do not pick BEAM for hot UI paths.** It's the wrong tool. Use it for the relay tier; escape to Rust NIFs (via Rustler) for any tight numeric loop.
- **Do not embed Julia in-process.** The runtime is too heavy. Out-of-process worker, JSON/MessagePack channel.
- **Do not write the verified core in Lean / Coq / Agda.** Spec it in Lean if it helps; ship Rust (with Verus / Kani) or SPARK (compiled in via FFI).
- **Do not ship Elm for the renderer.** The architecture is brilliant; the language is stagnant. Reproduce TEA in TypeScript or Dioxus.

The discipline of this matrix: **right tool, right job, no heroics.** A Tauri-like framework is large enough to need many languages; small enough that picking wrong on any of these five is a multi-quarter setback.
