# Sandboxing and Plugin Runtime

> A 2026-era desktop framework cannot ship a "just dlopen the plugin" model and expect to be taken seriously. Plugins must run in a capability-controlled sandbox, ideally with hard memory/fuel limits and an interface DSL that prevents ambient authority from leaking in. This is the single highest-leverage architectural decision in the framework — and the WebAssembly Component Model has won.

## WebAssembly Component Model (WIT)
**What it is:** Language-agnostic interface DSL (`.wit` files) for WASM components.
**Superpower:** Components have *no ambient authority* — every import is explicit, capability by construction. WIT models resources via linear handles. Composition is sound.
**Where it plugs in:** *The* plugin sandbox. Compile any plugin to a component, host grants only the WIT-typed capabilities it needs (FS handle for plugin's data dir, network handle to one origin).
**Maturity:** Preview 2 stable; Preview 3 (async) in flight 2025-2026.
**Home:** https://component-model.bytecodealliance.org/

## WASI (WebAssembly System Interface)
**What it is:** Capability-based POSIX-ish syscall layer for WASM.
**Superpower:** Preopened directories and sockets — a module can *only* access resources the host explicitly hands it. No `/etc/passwd` traversal possible. WASI-NN, WASI-HTTP, WASI-Sockets all cap-based.
**Where it plugs in:** The kernel-style enforcement layer beneath WIT. Maps directly onto Tauri's existing scoped permission model with hard enforcement.
**Maturity:** WASI 0.2 stable (2024); 0.3 in progress.
**Home:** https://wasi.dev/

## Wasmtime
**What it is:** Reference WASM runtime in Rust (Bytecode Alliance).
**Superpower:** Fuzz-hardened, formally verified codegen via Cranelift's ISLE; epoch deadlines, fuel metering, memory limits, store isolation.
**Where it plugs in:** The default embedding runtime. Production at Fastly, Shopify Functions, Cosmonic, Microsoft Hyperlight.
**Maturity:** Battle-tested.
**Home:** https://wasmtime.dev/

## Wasmer
**What it is:** Alternative WASM runtime with multi-engine support.
**Superpower:** Pluggable backends (Cranelift, LLVM, Singlepass) and broader language SDKs.
**Where it plugs in:** Reasonable alternative if you need their specific embedding APIs; Wasmtime is the safer default.
**Maturity:** Mature.
**Home:** https://wasmer.io

## Hyperlight (Microsoft)
**What it is:** Micro-VM for running WASM/native guests with VT-x/AMD-V isolation, microsecond startup.
**Superpower:** Hardware virt boundary on top of WASM — defense in depth, sub-millisecond cold start.
**Where it plugs in:** Heavyweight for desktop, but conceptually relevant when plugin trust is very low (think: third-party authentication helpers).
**Maturity:** Open-sourced 2024; Azure-internal use.
**Home:** https://github.com/hyperlight-dev/hyperlight

## Extism
**What it is:** "Plugins for everything" — wraps WASM plugins with simple host SDKs in many languages.
**Superpower:** Lower friction than raw component model; nice plugin-author DX.
**Where it plugs in:** Pragmatic shortcut to a WASM plugin system today, while you wait for Component Model preview 3 to settle.
**Maturity:** Stable.
**Home:** https://extism.org

## FIDL (Fuchsia IDL)
**What it is:** Capability-secure IPC interface DSL for Google's Fuchsia OS.
**Superpower:** Channels carry typed messages plus handle (capability) transfer; the entire OS API surface is FIDL.
**Where it plugs in:** Reference design for what a capability-aware plugin IPC looks like at OS scale.
**Maturity:** Battle-tested in Fuchsia.
**Home:** https://fuchsia.dev/fuchsia-src/concepts/fidl

## Lucet (archived)
**What it is:** Ahead-of-time WASM compiler, Fastly's original CDN runtime.
**Superpower:** Fast cold start, designed for thousands of tenants per process.
**Where it plugs in:** Don't — merged into Wasmtime in 2021. Listed only because old docs still reference it.
**Maturity:** Archived.
**Home:** https://github.com/bytecodealliance/lucet

## Recommendation for this framework

**Build the plugin system on Wasmtime + WASI + Component Model.** This is the single most-impactful architectural choice in the framework, and the alternatives all have specific defects: native dlopen has no isolation, Lua/Rhai are single-language, JavaScript-via-V8 is fat and slow to start. WASM components solve the polyglot story (Rust, Go, JS, Python, C# all compile to the same ABI) *and* the sandboxing story (capabilities are the only way to do anything) *and* the resource-limit story (Wasmtime epoch deadlines + fuel + memory caps) in one stack.

**The migration path matters.** Component Model preview 3 (async) is still settling. While you wait, ship **Extism**-flavored ergonomics for plugin authors today, with a clean upgrade story to raw Component Model when preview 3 lands. Don't lock plugin authors into Extism's proprietary types — keep WIT as the source of truth and use Extism only as a friendlier embedding wrapper.

**Per-plugin capability grants happen in WIT.** Define your framework's surface as a WIT `world` with explicit imports for FS, network, dialog, clipboard, etc. Each plugin's manifest (in Pkl — see `configuration.md`) declares which subset of imports it needs; the host grants only those. This is the same pattern as Tauri's existing scoped permissions, but enforced at the WASM module boundary instead of at runtime via JS allowlists.

**Hyperlight is a "future option," not today's pick.** Hardware virt isolation per plugin is overkill for typical desktop use. Note it for the day a customer wants to host third-party untrusted code (auth helpers, AI agents executing user code) — that's the moment to layer it under Wasmtime.

Steal FIDL's mental model even if you don't ship FIDL: typed channels that carry both messages *and* capability handles is the right shape for any IPC layer that takes security seriously. Cap'n Proto's RPC model gets you 80% of this in user space; WIT gets you the other 20% by making capabilities first-class in the type system.
