# DSL Suggestions for a Tauri-like Framework

Curated, opinionated picks of domain-specific languages worth borrowing, embedding, or stealing ideas from when designing a Rust + webview desktop framework. Sister folder to `languages/` (general-purpose languages live there).

## How to read this folder

Each topic file is a focused shortlist with a "what / superpower / where it plugs in / maturity / home" block per DSL, then a recommendation paragraph that names a winner. We are deliberately pickier than the research dump: when two DSLs overlap, we crown one and explain why.

## Topic index

- [`schemas-and-ipc.md`](./schemas-and-ipc.md) — IDLs and serialization (Protobuf, Cap'n Proto, FlatBuffers, MessagePack, Bebop, Smithy, GraphQL SDL, JSON Schema, TypeSpec, Pkl).
- [`policy-and-permissions.md`](./policy-and-permissions.md) — Cedar, Rego, Biscuit, Macaroons, OSO Polar, Casbin, SpiceDB, XACML.
- [`configuration.md`](./configuration.md) — Pkl, Dhall, CUE, Nickel, KCL, Jsonnet, Starlark, HCL.
- [`sandboxing-and-runtime.md`](./sandboxing-and-runtime.md) — WIT / Component Model, WASI, Wasmtime knobs, Hyperlight, Extism.
- [`state-machines-and-modeling.md`](./state-machines-and-modeling.md) — TLA+, PlusCal, Quint, P, Alloy, ProB, XState, SCXML, Harel statecharts.
- [`ui-and-styling.md`](./ui-and-styling.md) — .slint, QML, RSX (Dioxus), Leptos `view!`, Makepad live DSL, SwiftUI-style builders, Tailwind, UnoCSS, vanilla-extract, Lightning CSS.
- [`gpu-and-shaders.md`](./gpu-and-shaders.md) — WGSL, GLSL, HLSL, Slang, Rust-GPU, CUDA, Halide, Triton, Futhark, ISPC, MLIR, TVM.
- [`parsing-and-formats.md`](./parsing-and-formats.md) — Kaitai Struct, Hammer/Nail, Pest, Ragel, ANTLR, RE2, Hyperscan, P4, Wireshark Lua dissectors, Scapy.
- [`sync-and-crdt.md`](./sync-and-crdt.md) — Automerge, Yjs, Loro, Replicache/Zero, Electric SQL, Iroh, libp2p, Hypercore, Braid-HTTP, Differential Dataflow.
- [`crypto-and-supply-chain.md`](./crypto-and-supply-chain.md) — Noise Protocol, HACL*/EverCrypt, Cryptol, Jasmin, SLSA, in-toto, TUF, Sigstore, CycloneDX/SPDX, OSV.
- [`observability-and-telemetry.md`](./observability-and-telemetry.md) — PromQL, LogQL, OpenTelemetry semantic conventions, Rust `tracing`.
- [`verification-and-analysis.md`](./verification-and-analysis.md) — Semgrep, CodeQL, Soufflé/Datalog, Frama-C/ACSL, Coccinelle/SmPL, Egglog, Liquid Haskell refinements.
- [`docs-and-content.md`](./docs-and-content.md) — MDX, Typst, Asciidoc, Quarto, Antora, Djot, Pollen.
- [`top-picks-by-concern.md`](./top-picks-by-concern.md) — Single matrix mapping framework concerns to top DSL picks.

## If you only adopt five DSLs

A modern Tauri-like framework gets the best ROI from these five. Everything else is incremental.

1. **WIT + Component Model** — the plugin system. Capability-typed, polyglot, sandboxed. This is the single most-leveraged choice in the framework.
2. **Cedar** — the IPC/permission policy DSL. Designed to be analyzable, Dafny-verified, Rust-native, faster than Rego for typical authz, and lets you statically prove "no plugin can ever do X."
3. **Pkl** — the manifest and config language. Apple-backed, generates typed Rust + TS bindings from one source, validates at load, beats Dhall/CUE on developer ergonomics.
4. **MessagePack** — the hot-path Rust↔webview wire format. JSON-shaped, ~30-50% smaller, supported in every language, no codegen ceremony. Use Bebop or Cap'n Proto for the structured/plugin boundary instead.
5. **WGSL** — the GPU story. Aligns with the webview's natural API (WebGPU), runs through `wgpu` natively, portable to Metal/Vulkan/DX12 via `naga`. No need for HLSL/GLSL/Slang unless you target advanced rendering.

## Editorial stance

- **Capabilities beat ACLs.** Every modern security-flavored DSL converges on capability-passing (Cedar, WIT, Biscuit, Pony, WASI). Pick that frame and stick to it.
- **Analyzability matters more than expressiveness.** Cedar over Rego, Dhall/CUE over Jsonnet, Pkl over YAML-with-includes. A DSL you cannot reason about statically is a CVE pipeline.
- **Codegen one schema into many languages.** Pkl, Smithy, TypeSpec all do this; Pkl wins for our shape because the codegen targets are exactly Rust + TS.
- **WASM Component Model is the long-term plugin bet.** Anything you do today should be migratable to it.
- **Don't invent your own ABI, parser, crypto, or policy engine.** Each of those has at least one verified or analyzable DSL ready to embed.
