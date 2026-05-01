# carbon-native — Roadmap (v0.1 → v1.0+)

> A consolidated, opinionated roadmap distilled from a triage of ~210 markdown docs in `carbon-ideas/` plus six cross-language plugin scaffolds in `carbon-ideas/_extracted/`. Each epic links back to the source files it derives from. Every "kill" decision names the doc and the reason. Every "design-for-not-implement" item names what we leave room for and what we refuse to ship.
>
> The frame: **carbon-native is a Tauri/Electron alternative built around a tiny ≤1.5 MB kernel `carbon-mini.exe` (Rust + tao + tiny-skia + Taffy + fontdue + rquickjs/QuickJS) and dynamically-loaded native plugins via a stable C-ABI. NOT a webview. JS engine is QuickJS, not V8. CPU rasterizer, not GPU. Apps ship as compiled QuickJS bytecode bundles.** Keep this in your head when reading the rest — most contradictions in `carbon-ideas/` come from authors forgetting one of these constraints.

---

## 0. How to read this doc

- Sections **1–3** are the load-bearing decisions: read these first.
- Section **4** is the guardrail list (the "we explicitly do not do this" rules), distilled from `carbon-ideas/bad practises/` and agent rejections.
- Section **5** is the epic catalog grouped by area, in priority order.
- Section **6** is the version-by-version timeline mapping epics to releases.
- Section **7** lists what we explicitly killed and why.
- Section **8** lists open questions still needing a call.
- Section **9** is a per-source-doc index so you can verify nothing got lost.
- Path conventions: `carbon-ideas/...` paths are relative to the project root. Source-citation format is `path§section-or-anchor`.

---

## 1. The single most important architectural decision

**Are carbon-native plugins in-process forever, or do we commit to a tiered model (in-process / subprocess / WASM) by v2?**

Every other plugin-architecture decision hangs off this. The wrong answer either over-engineers v1 (we plumb a process boundary we never need) or paints us into a corner (we ship a Pulse-Audio-shaped in-process-only world and inherit the same CVE history).

**Decision (call this LOAD-1):** **In-process default for v1, subprocess opt-in by v1.5, WASM tier deferred to v2 if a marketplace use case lands, never otherwise.**

**Constraints baked into v1 ABI design so future tiers layer on without a third major-version break:**

1. **Handles only — no raw pointers in the ABI surface.** Every long-lived resource crosses the boundary as an opaque `Handle<T>` (generation:slot u64), never as a Rust/C pointer. Source: `carbon-ideas/SDK/docs/05-resource-handles.md`; `carbon-ideas/features/security/07-plugin-abi-security.md§Handle/capability passing only`.
2. **No plugin-side closures captured by the host.** The host never holds a function pointer obtained from the plugin past the call that produced it; everything is dispatched through stable v-table slots. Forces this on Rust SDK design.
3. **MessagePack-tagged-union values cross the boundary, not raw structs.** Means rkyv/wire-format upgrades are localised. Source: `carbon-ideas/SDK/docs/01-plugin-abi.md§3-4`.
4. **Capability tokens, not direct OS handles.** The host hands plugins `CapHandle<T>`; the plugin can't `dup`/`mmap` the underlying resource. Source: `carbon-ideas/features/security/01-capability-model.md§Implementation in Carbon`.
5. **Per-frame plugins (`before_paint`, `after_paint`) MUST stay in-process forever.** 5,000ns subprocess IPC × 10 plugins × 144fps = 7ms/frame, which eats half the frame budget. Source: `carbon-ideas/features/performance/06-ipc-and-plugin-boundary.md§The transports`.

### Three sub-decisions stacked under LOAD-1

**SUB-1.1 (LOAD-2). Single-language plugin SDK at v1.0 (Rust); Zig as v1.1 if demand or if Zig is already in carbon-native's toolchain.** Drop C# (NativeAOT 5–15 MB minimum per plugin = 3–10× the kernel itself), drop Go (runtime conflict on Linux when two Go-built `.so`s load in one process; ~2–6 MB minimum). The "TypeScript plugin" concept is a category error — the runtime IS the JS engine; "TS plugins" are just npm code in the user's bundle. Document `carbon_sdk.h` for tier-2 community authoring in C/C++/Zig. Source: cross-language scaffolds in `carbon-ideas/_extracted/*/docs/architecture.md` + agent F's binary-size analysis per language.

**SUB-1.2 (LOAD-3). Single signed tar bundle with multi-platform dylibs as the distribution unit. NOT npm-style per-platform packages. NOT a bespoke SaaS registry until v3+.** The bundle is one tarball containing `plugin.toml`, `linux-x86_64.so`, `linux-aarch64.so`, `macos-aarch64.dylib`, `macos-x86_64.dylib`, `windows-x86_64.dll`, README, LICENSE. v1: URL+sha or git install. v1.5: static-file registry index (Cloudflare Pages bucket is enough). Source: `carbon-ideas/production/runtime-v1/04-plugin-distribution.md` (stripped of registry); rejecting `carbon-ideas/production/babel-and-modules/05-native-bridges.md§4` napi-rs path.

**SUB-1.3 (LOAD-4). Manifest format is `plugin.toml` shipped in the bundle, NOT `[package.metadata.<framework>]` in `Cargo.toml`.** Cross-language ground truth; SDKs cross-check against language-native build files but never replace them. Source: `carbon-ideas/SDK/docs/10-manifest-schema.md`.

---

## 2. Decisions made (with rationale)

The triage produced ~25 either/or calls that the docs left unresolved. Each is documented here so future contributors don't relitigate.

### 2.1 DSL: keep, subset, or kill?
**SUBSET.** Keep `@needs(...)` (the permission collector — the highest-leverage construct), `asset("./...")` (compile-time hash + bundle entry), the **type-generation pipeline** that backs `native fn` (so plugin commands are typed `imports`), `using` (TC39 standard), and a `/** @worker */` JSDoc-tagged free-variable analysis (preserves the worker-boundary capture check). **Drop:** the textual preprocessor entirely, `draw F() { ... }` blocks (closed-vocabulary subset of JSX), `on plugin.event(p) { }` (saves one `listen()` line — not worth a syntax), `native fn`/`native signal` keyword forms (replace with typed `imports` from `@plugins/<name>` driven by the type generator), `worker fn` keyword (replace with JSDoc + a TS transformer plugin). Net: the DSL becomes a set of *analyses on standard TS*, not a grammar. This eliminates the labelled-statement preprocessor (`carbon-ideas/DSL/docs/02-compilation.md§The draw F(...) case` — the doc itself flags this as the only non-AST step), unblocks any future SWC/Oxc port, and removes the contributor-onboarding tax of "learning eight non-TS shapes." Sources: `carbon-ideas/DSL/docs/01-syntax.md`, `02-compilation.md`, `04-permissions.md`, `06-asset-pipeline.md`, `07-worker-boundary.md`, `08-draw-blocks.md`. Cross-confirmed by agents D and E.

### 2.2 CLI language: TS-on-Bun, full Rust, full Zig, or hybrid?
**Stay on TS-on-Bun for the build pipeline through v1.0 (Babel + Bun.build is where the cycles go). Grow the existing Rust shim into a Rust CLI shell for the operations surface (signer, publish, icon, bundle, doctor) by v1.0. Do NOT use Zig for the CLI.** The shim already exists; growing it for ops + delegating build to Bun is a strict superset of both single-language proposals.

| Dimension | TS-on-Bun (current) | Hybrid (TS+Rust shim, recommended) | Full Rust | Full Zig |
|---|---|---|---|---|
| Cold-start ms (cache hit) | 35–80 ms | 5–15 ms (shim) | 5–15 ms | 5–15 ms |
| Calling Bun.build / Babel | native | TS path is native; Rust spawns Bun for `dev`/`build` | spawn Node sidecar | spawn Node sidecar |
| Calling Rust crates (notify-rs, aws-sdk-s3, ed25519-dalek, miette, clap, image/ico/icns, tokio) | none directly | full access on Rust path | native | FFI to same Rust crates anyway |
| Contributor pool | huge | medium-large | medium | tiny (Zig pre-1.0) |
| Distribution | Bun must be installed | shim is small native; rest is JS | single static-linked binary | single static-linked binary |
| Effort to migrate | 0 | 0 (already done) | 6–10 weeks | 8–12 weeks (then re-FFI back to Rust crates) |

The Zig question is a temptation that costs months and gains nothing measurable for a build tool. Zig **does** earn a slot elsewhere (see 2.21). Sources: agents D and G converged with slightly different phrasings; the synthesis above keeps Bun where it speeds builds and adds Rust where it speeds ops. `carbon-ideas/production/runtime-v1/00-overview.md§Q2`; `carbon-ideas/features/performance/11-build-toolchain-and-dev-loop.md§Bun vs Node vs Deno`.

### 2.3 Bundler: esbuild, SWC, or Bun.build?
**Bun.build.** Three docs disagree (`carbon-ideas/production/runtime-v1/02-build-pipeline.md§3` says esbuild; `carbon-ideas/production/babel-and-modules/02-babel-migration-strategy.md§3` says SWC for the output pass; current state is Bun.build). All three converge on the same answer in 2026: Bun's transformer is SWC-class, so Bun.build IS the SWC output pass, with zero migration cost. **Drop preset-env and preset-typescript from the Babel pipeline today — Babel runs only the DSL visitors and `preset-solid`.** Source: agent D's analysis.

### 2.4 Build cache (key=blake3 of source + DSL plugin version + DSL spec version + preset options hash)
**Adopt P0.** Single biggest win in the entire triage: warm rebuild on 200 files goes from 8–16 s to ~10 ms (~240×); edit-one-file goes from ~12 s to ~50 ms. Filesystem-sharded for v1, escalate to SQLite past 10k modules. Source: `carbon-ideas/production/babel-and-modules/02-babel-migration-strategy.md§Caching`.

### 2.5 Plugin sandboxing: in-process forever, or tiered model?
**Tiered, but stage gated by real demand.** v1 = in-process default (current). v1.5 = `isolation = "subprocess"` opt-in for known-untrusted plugins (image decoders, anything parsing internet bytes). v2 = WASM tier IF a marketplace use case lands. Reject `carbon-ideas/runtime-v1/06-polish-checklist.md§Plugin sandboxing (v1 floor)`'s claim that v1 ships process-isolation by default — that's a v2-grade promise smuggled into v1. Source: agents A, C, F all converged.

### 2.6 Updater protocol: TUF or Tauri-shape ed25519?
**Tauri-shape ed25519 + signed manifest + A/B partition + crash-counted auto-rollback for v1. Sigstore Rekor optionally in v2. Full TUF only at v3+ if enterprise demands.** TUF's 5-role offline-root infrastructure (3-of-5 humans in different jurisdictions, hardware HSMs, daily timestamp rotation) is a multi-year operational practice, not a v1 ship. Sources: `carbon-ideas/production/runtime-v1/03-publish-and-updater.md§latest.json` vs rejected `carbon-ideas/features/architecture/15-update-and-distribution.md§D-140`; agent C.

### 2.7 Char framework: replace Solid or layer on Solid?
**Layer on Solid. Cherry-pick five wins as a `solid-extensions` package; do not rewrite Solid.** Char (`carbon-ideas/framework/docs/00-12`) is a 13-document spec with no implementation referenced anywhere in the actually-shipped code. Replacing Solid is 3–6 person-months for a 10–20% delta and regression risk on the dependency-graph kernel that Solid has matured for years. The five wins worth bringing over:
1. Lane-aware scheduler integration (Solid's scheduler isn't lane-aware).
2. Per-style-key bind layer (`bindStyle`).
3. `useBox` / `useMeasured` post-layout signal pattern.
4. `nativeSignal` with `latest`/`all`/`throttle` coalesce policy first-class.
5. Scope-tree generality (frameScope, passScope, gestureScope) for DSL `using`/draw/gesture support.

Source: agent A.

### 2.8 Renderer: tiny-skia (CPU) or Skia/Vello/Impeller (GPU)?
**tiny-skia (CPU), forever in the kernel.** ~70% of `carbon-ideas/features/performance/04-rendering-and-gpu.md` and `carbon-ideas/features/architecture/05-rendering-and-gpu.md` were written assuming Skia GPU + GANESH/GRAPHITE + Vulkan/Metal/D3D12 — none of that applies. The CPU path actually makes several things *easier*: deterministic CI rasterization for free, offscreen rendering trivial, no GPU device-loss recovery, no shader compile jank, no W^X issues, no driver matrix. wgpu may live in an opt-in canvas plugin (see 2.10) but never in the kernel. **Damage tracking is P0** specifically because we're CPU-rastered (idle frame 5 ms → 0 ms, 20–40% laptop battery improvement). Sources: agents A, B, C all flagged this independently.

### 2.9 Storage and networking: kernel or plugins?
**Plugins.** rusqlite + sqlx ≈ 1+ MB; reqwest + hyper + rustls + hickory-dns ≈ 2–4 MB. Both blow the 1.5 MB kernel budget on their own. Ship as `carbon-sql` and `carbon-net` plugins. The architecture docs (`carbon-ideas/features/architecture/13-storage-and-persistence.md`, `14-networking.md`) don't separate must-be-in-kernel from shipped-as-plugin; this roadmap does. Source: agent A.

### 2.10 wgpu in the kernel?
**No, only in the canvas plugin.** wgpu (~2.5 MB with `dx12+wgsl`) is currently statically linked into mini and is the largest single chunk of the 4× binary-size overage (current 6.3 MB vs target 1.5 MB). Extract it into the canvas plugin (`carbon-canvas` Layer 2) — see Epic OPT-1.

### 2.11 Tokio in the kernel?
**Probably not.** carbon-mini's UI loop is event-driven via tao, not async-IO bound. Tokio in the kernel costs ~300–700 KB binary. Pushing it into the `carbon-net` plugin (where it's actually needed) is a binary-size win missing from every doc. **Verify with profiling once Tracy zones land (Epic OPT-2)** before removing; this is an opportunity worth investigating, not a confirmed cut. Source: agent B.

### 2.12 Allocator: system, mimalloc, or hardened?
**mimalloc as global allocator in the kernel.** One `#[global_allocator]` line; ~30 KB binary cost; ~10–20% steady-state throughput on bursty GUI alloc patterns (Taffy + scene-graph + IPC envelopes). The hardened-allocator option (`scudo`/`mimalloc-secure`) goes only into subprocess-tier plugins where it has a defensible threat model — not in the kernel where Rust's memory safety already covers it. Source: `carbon-ideas/features/performance/02-memory.md§Recommendation for Carbon`.

### 2.13 Release profile: opt-level=z or O3?
**Keep `opt-level=z, lto=fat, codegen-units=1, panic=abort, strip=symbols`.** `carbon-ideas/features/performance/01-startup-and-binary.md§What to defer` says "use -O3" — the doc was written assuming a Skia-bundled binary where size headroom was already lost. With our 1.5 MB target and CPU/event-driven kernel (not interpreter-loop-heavy), `z` is correct. -O3 would buy ~5–15% steady-state for ~150–400 KB binary cost. **Add `--icf=safe`** (free 1–8% size win, not yet enabled). Source: agent B.

### 2.14 Per-call capability check: hashmap or integer-indexed?
**Integer-indexed handle-table only. ~1 ns per check.** Implementing per-call cap as a string-keyed hashmap or per-frame HMAC would 5–10× IPC overhead and kill our perf differentiator vs Tauri/Electron. Source: agent C.

### 2.15 IPC: in-process direct call vs serialized?
**In-process direct call. No serialization for plugin payloads in v1.** rkyv/MessagePack/batching are cross-process futures. The cross-process IPC chapter (`carbon-ideas/features/architecture/11-ipc-and-messaging.md`) is largely irrelevant given our architectural bet. Worker-IPC envelope (UI thread ↔ engine thread) is the one place to add MessagePack — typed arrays cross without re-encoding (~150 KB JS bundle cost). Source: agents A, E.

### 2.16 ABI symbol export: per-hook symbols or single `carbon_plugin_entry`?
**Migrate to single `carbon_plugin_entry` returning v-tables (`CarbonHostV1*`, populates `CarbonPluginV1*`) gated by `struct_size` for forward-compat.** Today's per-hook symbol design (`carbon_plugin_register`, `_before_paint`, ...) breaks forward-compat — adding a new hook requires every old plugin to expose a new symbol; the host has to `dlsym(NULL on miss)` and gate on null. After 3–4 hooks you have a "is this symbol present?" pyramid that's exactly what `struct_size` exists to avoid. Migration: ship `carbon_plugin_entry` as new optional symbol; host prefers it; falls back to per-hook for one minor; remove fallback. Source: `carbon-ideas/SDK/docs/01-plugin-abi.md§7`; agent F.

### 2.17 Permission model: structured kinds or named tags?
**Both layered.** Structured kinds (`fs.read: paths=[glob]`, `net.http: urls=[prefix]`, `clipboard.read: types=[mime]`, `rpc.call: targets=[plugin::cmd]`) are the host-enforced ground truth — the doc's design (`carbon-ideas/SDK/docs/02-permission-model.md`). Named-bundle UX (`allow-read-clipboard` declared as `[[permissions.required]] kinds = [{kind="clipboard.read"}]`) wraps them for plugin authors and matches Tauri v2 ergonomics — what the cross-language scaffolds reach for. Reject scaffolds' raw-tag-only model — loses scope. Add per-platform grants (`platforms = ["macos"]`). Per-window scoping ships in v2. Source: agents C, F.

### 2.18 Plugin signing: Ed25519 + lockfile, Sigstore, or none?
**Ed25519 plugin signing in v1 with public key in `carbon.toml [publishers]` or system trust store. Sigstore keyless via OIDC in v2.** Today plugins load from absolute path with zero integrity check beyond what the OS gives — the worst current security gap. Verify before `dlopen`: ed25519 signature → sha256 of dylib bytes → anti-rollback counter → ABI version handshake. Source: agent C.

### 2.19 Loader hardening: required for v1?
**Yes, P0.** `LoadLibraryExW(LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)` on Windows; clear `LD_PRELOAD` / `LD_LIBRARY_PATH` / `LD_AUDIT` / `DYLD_INSERT_LIBRARIES` on Linux/macOS; require Hardened Runtime + notarization on macOS. Walk plugin's exported-symbol table; reject if more than `carbon_plugin_entry` is `STB_GLOBAL/default-vis`. Cheap; covers the entire DLL-planting attack class. Source: `carbon-ideas/features/security/07-plugin-abi-security.md§Loader hardening`.

### 2.20 Hot reload of plugins in production?
**No. Hot reload is dev-only. Production builds disable it via cargo feature.** It's a code-execution channel; an attacker who can write to the plugin dir gets RCE if reload is on in release. Source: `carbon-ideas/features/security/07-plugin-abi-security.md§Hot reload`.

### 2.21 Best place to add Zig?
**`zig cc` as the cross-compiler in the CLI's build pipeline.** Solves "ship binaries to all three OSes from any host" without juggling MSVC + Xcode + glibc-version-N. Doesn't add a language carbon code is written in; doesn't pay a contributor-pool tax. S effort; no ABI risk (Zig is shipped as a binary toolchain, not a code dep). Plus document `carbon_sdk.h` for tier-2 plugin authoring (Zig's C-interop story is excellent). Source: agent E.

### 2.22 IPC schema and worker boundary format?
**TOML for `plugin.toml` and `carbon.config.ts`. JSON for plugin command IPC (low-frequency; debuggability matters). MessagePack via `rmp-serde` + `@msgpack/msgpack` ONLY on the worker IPC envelope** (UI thread ↔ engine thread), where typed arrays warrant the 30–50% size win. Skip Cap'n Proto, FlatBuffers, Protobuf, Bond, Avro, ASN.1, RIB, Bebop, CBOR. Source: agent E.

### 2.23 Multi-framework promise (DOM-less React/Vue/Svelte/Preact/Lit)?
**Killed.** `carbon-ideas/findings/03-domless-react-native-bindings.md` proposes ~5000 LOC across React/Vue/Svelte/Lit adapters + 1500 LOC DOM shim + ResizeObserver/MutationObserver/IntersectionObserver implementations + Shadow DOM emulation + getBoundingClientRect synchronous layout flush. 6–12 person-months of work that contradicts the "pick one architectural axis" guardrail. **Make "Solid-only" an explicit promise, not a temporary state.** Source: agent A.

### 2.24 Inter-plugin RPC?
**Skip in v1.** None of the 4 reference plugins (clipboard, image, audio, fast-math) call each other. Cycle detection threads through every invoke. Premature complexity. Add when a real plugin pair demands it; design when added is host-mediated (no direct fn-pointer passes across hot-reload boundaries). Source: `carbon-ideas/SDK/docs/08-inter-plugin-rpc.md§8`.

### 2.25 Mobile, web target, AI codegen, visual editor, distributed plugins, CRDT collaboration, deterministic replay?
**Killed for v1, mostly killed for v2.** See section 7 ("Killed for good") for the full list. Short version: each is a multi-year company on its own. Carbon's pitch is "tiny native runtime + capability codegen + Solid + tiny-skia." Anything that contradicts those four words is scope creep.

---

## 3. Net priority commitments

### P0 commitments for v0.5 / v1.0 (do or die)
1. **Extract wgpu / cpal / image-decoders out of `carbon-mini` static link** (Epic OPT-1) — closes the 4× binary-size gap.
2. **mimalloc global allocator + Tracy zones for cold-start + per-frame** (Epic OPT-2) — one line + measurement; without Tracy every other perf prioritization is guessing.
3. **Window-level damage skip — don't render unchanged frames** (Epic OPT-3) — idle CPU 5 ms → 0 ms, 20–40% laptop battery; high leverage given CPU rasterizer.
4. **Capability codegen + handle-id dispatch + per-realm tables + glob-bound roots + generated permissions lockfile** (Epic SEC-1) — the load-bearing security idea; everything else is downstream.
5. **Plugin signing + load-time verification + LoadLibraryExW safe flags + ABI version handshake + `carbon_plugin_entry` v-table consolidation** (Epic SEC-2 + Epic PLG-1) — closes the worst current gap and unlocks future ABI evolution.
6. **Platform code signing + simple Ed25519 signed updater + key rotation + A/B partition crash-counted auto-rollback** (Epic DIST-1) — distribution is impossible without it.
7. **Build cache + drop preset-env / preset-typescript from Babel** (Epic CLI-1) — single biggest dev-loop win (240× warm rebuild).
8. **Drop the textual preprocessor and `draw`/`on`/`native fn`/`worker fn` keyword forms from the DSL** (Epic DSL-1) — removes the only non-AST step and the contributor-onboarding tax; preserves the load-bearing wins.
9. **AccessKit accessibility tree integration in stdlib components** (Epic A11Y-1) — non-negotiable for enterprise pickup; impossible to retrofit.
10. **Real text shaping: rustybuzz + cosmic-text + icu_bidi + per-script font fallback** (Epic TEXT-1) — biggest hidden engineering bill the docs handwave; ~25% of users use IME/CJK/RTL.

### P1 commitments for v1.0 → v1.x
- Reactive HMR (signal-graph-preserving) (Epic CLI-2)
- Headless / SSIM golden-bank tests (Epic TEST-1)
- Reproducible builds + symbol upload (Epic DIST-2)
- Cargo-zigbuild hermetic cross-build (Epic DIST-3)
- Compile-time scene-graph flattening + subtree damage cache (Epic OPT-4)
- Solid-extensions (lane-aware scheduler, useBox post-layout, nativeSignal coalesce policies) (Epic FRAME-1)
- Devtools 4-panel inspector with CDP-shaped wire protocol (Epic DEV-1)
- Plugin hot reload (drop-state then `Persist`) (Epic PLG-3)
- Plugin distribution v1 (URL+sha+git install + `carbon-plugins.lock`) (Epic PLG-4)
- Type-generation pipeline `plugin.toml → .d.ts` + tsserver plugin (Epic CLI-3)
- ABI versioning policy enforced at load (Epic PLG-7)
- Hardened in-process tier (mimalloc-secure for plugins, `PR_SET_NO_NEW_PRIVS`) (Epic SEC-3)

### Defer to v2
- Subprocess plugin tier opt-in
- Per-window capability scoping
- WASM plugin tier (only if marketplace lands)
- Sigstore keyless via OIDC + SLSA L3 attestation
- Time-travel devtools
- Stdlib v2 (RichText, Table, DnD, ScrollLinked, Terminal as plugin)
- Web target (CanvasKit-WASM render-only; narrow scope)
- Mobile prototype (architectural keep-doors-open in v1; research-grade only in v2 if budget)

### Killed for v1.0 / mostly killed thereafter
See Section 7.

---

## 4. Guardrails (the "do not do" list)

Each is a one-line rule. Source citations point to the doc that motivates it. CI / clippy / code review enforces.

### Architectural guardrails
- **G1.** Single architectural axis: tiny kernel + native plugins + capability codegen + CPU rasterizer. PRs that contradict this need an ADR. (`bad practises/01§1`)
- **G2.** Single-process v1; sandbox tier is v2 research. New plugin types declare which model. (`bad practises/01§2,§5`)
- **G3.** Four trust tiers, four nouns: Module / Capability / Extension / Native binding. Use these terms; reject conflations. (`bad practises/01§3`)
- **G4.** Internal modules only for v1; mark plugin API `#[doc(hidden)]` until 6 months stable. (`bad practises/01§4`)
- **G5.** Solid-only is the explicit promise. No DOM-less React/Vue/Svelte adapters. No "framework-agnostic templates." (`bad practises/01§6`, `bad practises/08§17`, agent A's findings/03 rejection)
- **G6.** Mechanical layering, no App→GPU shortcuts. Cargo workspace dependency rules enforce. (`bad practises/01§7`)
- **G7.** Desktop-only by design. No "mobile is coming." (`bad practises/01§8`)
- **G8.** HMR scope explicit: frontend ✓, Rust ✗. (`bad practises/01§9`)
- **G9.** Headless mode first-class in v1 (free given tiny-skia). (`bad practises/01§12`)
- **G10.** Every window has explicit ID; no implicit `[0]` "main." (`bad practises/01§13`)
- **G11.** CLI verb budget — every new verb deletes a flag. (`bad practises/01§11`)

### Renderer guardrails
- **G12.** No Skia. No wgpu in the kernel. No Vello. No Impeller. tiny-skia + softbuffer is the choice. (Agents A, B, C cross-confirmed)
- **G13.** GPU device-loss recovery is N/A. CPU rasterizer "works always" is the simpler answer. (`carbon-ideas/bad practises/03§7` reframed)

### IPC / plugin guardrails
- **G14.** No JSON-everywhere on the IPC hot path; binary IPC for typed arrays. (`bad practises/02§1`)
- **G15.** No sync-over-async; bounded channels; codegen TS bindings. (`bad practises/02§3,§5`)
- **G16.** No panics in IPC handlers; `catch_unwind` at every FFI entry. (`bad practises/02§8`)
- **G17.** FIFO-per-window actor for command dispatch. (`bad practises/02§7`)
- **G18.** Built-in IPC tracer for soak testing + dev HUD. (`bad practises/02§12`)
- **G19.** No string-keyed dispatch on host APIs. Integer cap-handle table only. (`bad practises/02§5`, agent C)
- **G20.** No per-call HMAC over in-process IPC frames. (Agent C)
- **G21.** No Wasmtime in the kernel (~3–8 MB busts the 1.5 MB budget). (`carbon-ideas/features/architecture/02§D-021`, agent A)

### Native integration guardrails
- **G22.** macOS responder chain so Cmd+W/Q/M/, work without code. (`bad practises/04§1, bad practises/08§14`)
- **G23.** Real titlebar, system menu, NSResponder chain, drag-drop MIME, OS notifications, lifecycle awareness, theme tokens, paths, child process discipline, deep links, single-instance, main-thread enforcement. (`bad practises/04§1–15`)
- **G24.** App Sandbox only for MAS distribution; not for non-MAS. (`bad practises/04§13`, `bad practises/06§7`)

### Rust hygiene guardrails (clippy-enforced)
- **G25.** No `unwrap`/`expect` outside `main()` and tests (`clippy::unwrap_used` deny). (`bad practises/05§1`)
- **G26.** `parking_lot::Mutex/RwLock` over `std::sync::Mutex` on hot paths (~5× faster uncontended). (`bad practises/05§2`)
- **G27.** Sized Tokio runtime (2 workers + 8 blocking) — never `#[tokio::main]` defaults. (`bad practises/05§3`)
- **G28.** No `block_on` in command handlers. (`bad practises/05§4`)
- **G29.** Bounded `tokio::spawn` concurrency (Semaphore-cap). (`bad practises/05§5`)
- **G30.** Newtype every ID/path/URL across module boundaries. (`bad practises/05§8`)
- **G31.** No `Box<dyn Trait>` in 100Hz hot paths; generics or enum dispatch. (`bad practises/05§9`)
- **G32.** No eager `Lazy::new` with IO; explicit init in `main()` returning `Result`. (`bad practises/05§17`)
- **G33.** Build scripts thin; heavy work goes in `xtask` and commit generated code. (`bad practises/05§20`)
- **G34.** `default-features = false` baseline for every dep. (`bad practises/05§19`)
- **G35.** `// SAFETY:` comments on every unsafe block. (`bad practises/05§14`)
- **G36.** `#![forbid(unsafe_code)]` per module unless explicitly needed. (Agent C)

### Build / distribution guardrails
- **G37.** No fake cross-build. cargo-zigbuild is hermetic; Linux→Windows GUI signing happens on a Windows runner. (`bad practises/06§1`)
- **G38.** WiX 4 / 5 from day one (not WiX 3 EOL). (`bad practises/06§3`)
- **G39.** Multi-format Linux: AppImage + .deb at minimum; Flatpak/Snap deferred. (`bad practises/06§4`)
- **G40.** Bottom-up macOS codesign; never `--deep`. (`bad practises/06§5`)
- **G41.** Notarization in a separate CI job with poll-and-staple. (`bad practises/06§6`)
- **G42.** Minimal Hardened Runtime entitlements; refuse default `cs.allow-jit` and `cs.allow-unsigned-executable-memory`. (`bad practises/06§7`)
- **G43.** Cloud HSM signing first-class via `signCommand`. No single-laptop-cert SPOF. (`bad practises/06§8`)
- **G44.** A/B updater with crash-counted auto-rollback. (`bad practises/06§9`)
- **G45.** Signed update manifest with pinned pubkey. (`bad practises/06§10`)
- **G46.** Per-user installs by default; updater never assumes admin. (`bad practises/06§11`)
- **G47.** Reproducible builds (`SOURCE_DATE_EPOCH` + vendored deps + pinned toolchain + `--remap-path-prefix`). Without it, crash dumps are useless. (`bad practises/06§12`)
- **G48.** Asset allowlist; no auto-bundled binaries from registry post-install. (`bad practises/06§13`)
- **G49.** No auto-downloaded toolchains at build time. `doctor` reports missing tools and prints install URLs. (`bad practises/06§2`, Tauri pain point)
- **G50.** CI matrix matches release matrix exactly. (`bad practises/06§14`)
- **G51.** Stable plugin ABI / wit version locked from v1.0. (`bad practises/06§16`)

### Security guardrails (codified across `bad practises/07` and agent C)
- **G52.** Capability codegen from `#[command(capability=…, scope=…)]` is mandatory; sprawling string enums forbidden. (`bad practises/07§2`, `bad practises/08§3`)
- **G53.** No `shell:execute` without explicit allowlist; never an unscoped `shell.spawn` capability. (`bad practises/07§3`)
- **G54.** Validate paths: reject `..`, NUL bytes, UNC paths; canonicalise once at grant. (`bad practises/07§4`)
- **G55.** Strict CSP defaults — N/A (we don't ship a webview). (`bad practises/07§1,§5,§16`)
- **G56.** Telemetry off-by-default; consent UX before any send. v1 ships zero telemetry. (`bad practises/07§7`, agent C)
- **G57.** Plugin trust tiers: dev (no signing) / prod (mandatory signing). (`bad practises/07§8`, agent F)
- **G58.** Supply-chain: `cargo deny` + `cargo audit` + `cargo vet` for sensitive crates; npm `ignore-scripts=true`. (`bad practises/07§9`, agent C)
- **G59.** Dev server localhost-only; never bound to 0.0.0.0. (`bad practises/07§10`)
- **G60.** `Secret<T>` newtype + `zeroize` on drop + clippy ban on `Debug`. (`bad practises/07§11`)
- **G61.** Parameterised SQL only. (`bad practises/07§12`)
- **G62.** No hardcoded API keys; OS keychain via `keyring-rs`. (`bad practises/07§13`)
- **G63.** Deep-link confirm UX before action. (`bad practises/07§14`)
- **G64.** Signed update manifest with pinned pubkey. (`bad practises/07§15`)
- **G65.** Permissions are revocable and OS-bound. (`bad practises/07§17`)
- **G66.** Threat model committed to repo; quarterly ambient-authority review. (`bad practises/07§18`, agent C)
- **G67.** No anti-debug, no anti-VM, no integrity-timer loops, no obfuscators — explicit "we never ship these." (`carbon-ideas/features/security/17`)

### CLI / API guardrails
- **G68.** Stability tier per public API (Stable / Unstable / Experimental). (`bad practises/08§18`)
- **G69.** Denied capability call → structured error referencing `@needs` line, never "command not found." (Tauri pain point)

---

## 5. Epics

Each epic is one self-contained block: goal, deliverables, success criteria, effort, version target, dependencies, source docs.

### 5.A — Optimization & binary size

#### OPT-1. Extract wgpu / audio / image-decode to Layer-2 plugins
- **Goal**: Reduce kernel binary from 6.3 MB → ≤1.6 MB by moving wgpu (canvas), cpal/kira (audio), image decoders out of mini's static link.
- **Deliverables**: `carbon-canvas` plugin owns wgpu (`dx12+wgsl`) — only loaded when `canvas` feature is enabled in `carbon.toml`. `carbon-audio` plugin owns cpal. `carbon-image` plugin owns image-rs. `runtimes/mini` Cargo.toml drops these as path deps. `paint::paint` refactored to allocate Pixmap externally so `before_paint` plugins receive a real reference.
- **Success criteria**: `cargo bloat --release --crates` shows wgpu / cpal / image gone from mini. `dumpbin /HEADERS carbon-mini.exe` shows ≤1.6 MB. Demo apps (canvas-demo, audio-demo, image-viewer) work via plugins.
- **Effort**: M (3 weeks).
- **Version**: v0.5.
- **Depends on**: nothing (the plugin loader and ABI already exist).
- **Blocks**: OPT-2 (mimalloc + Tracy land cleaner once kernel is small).
- **Sources**: `carbon-ideas/features/architecture/05-rendering-and-gpu.md` (corrected for tiny-skia); `carbon-ideas/features/performance/01-startup-and-binary.md`; current Cargo.toml at `runtimes/mini/Cargo.toml:24-99`. Agent B.

#### OPT-2. Tracy zones + mimalloc allocator
- **Goal**: Switch global allocator to mimalloc; instrument every cold-start phase and per-frame phase with `tracy-client` zones.
- **Deliverables**: `#[global_allocator] static GLOBAL: mimalloc::MiMalloc = ...` in `runtimes/mini/src/main.rs`. ~50 LOC of `tracy-client` zone macros at `init()` phases (dyld → runtime init → allocator → JS engine → bytecode load → app entry → first scheduler tick → layout → paint → present) and per-frame phases. Feature-gated `tracy` cargo feature; default off.
- **Success criteria**: Tracy can capture a frame timeline; cold-start phases visible; mimalloc gives ~10–20% throughput on bursty alloc workloads (verify via micro-benchmark).
- **Effort**: S (1 week).
- **Version**: v0.2.
- **Depends on**: nothing.
- **Blocks**: OPT-3 (damage skip prioritization needs the profile), OPT-4 (subtree damage cache prioritization).
- **Sources**: `carbon-ideas/features/performance/01-startup-and-binary.md§Tools`; `carbon-ideas/features/performance/02-memory.md§Recommendation for Carbon`. Agent B.

#### OPT-3. Window-level damage skip (idle frames)
- **Goal**: Skip layout, paint, present, and event-loop work when reactive state is unchanged from the last frame; sleep until input or vsync.
- **Deliverables**: Per-frame state hash at frame start. If hash matches last frame, skip all work; sleep until next input / vsync. Thread the hash through scheduler, scene-graph builder, paint, present.
- **Success criteria**: Idle UI: 60 fps × 5 ms work → 0 ms work. CPU drops to ~0%. Battery life on a typical M-class laptop: 20–40% improvement on idle UIs.
- **Effort**: S (1 week).
- **Version**: v0.5.
- **Depends on**: OPT-2 (Tracy to verify).
- **Sources**: `carbon-ideas/features/performance/04-rendering-and-gpu.md§Damage tracking levels 1–2`. Agent B.

#### OPT-4. Subtree damage cache + compile-time scene-graph flattening
- **Goal**: When only a subtree changes, repaint only that subtree's bounding rect; cache pixmaps for static subtrees; lift JSX-statically-known regions to flat op-lists at build time.
- **Deliverables**: Per-subtree dirty-rect tracking with hierarchical flags. LRU of cached `tiny_skia::Pixmap`s keyed by (op-list hash, uniforms hash); auto-promote when reactive deps unchanged for 30 frames. Babel pass detects `<Canvas>` regions whose ops depend only on constants; emits a flattened `&'static [DrawOp]`. Runtime composites cached pixmaps with fresh raster for dynamic regions.
- **Success criteria**: Chrome-heavy app (settings page, dashboard) renders 50–90% less paint cost on idle interaction. Cached pixmap RAM bounded at 64 MB across all caches.
- **Effort**: L (5 weeks).
- **Version**: v1.0.
- **Depends on**: OPT-3 (damage tracking foundation), DSL-1 (stable JSX-to-op-list lowering).
- **Sources**: `carbon-ideas/features/performance/04-rendering-and-gpu.md§Damage tracking levels 3–4`; `carbon-ideas/production/v2/01-performance.md§1.1+§1.4`. Agent B.

#### OPT-5. Linker hardening (`--icf=safe` + RELRO + W^X + ASLR HE)
- **Goal**: Free 1–8% binary size win + defense-in-depth.
- **Deliverables**: `RUSTFLAGS="-C link-arg=-Wl,--icf=safe"` (mold/lld); RELRO + BIND_NOW on Linux; CFG on Windows; ASLR-HE everywhere.
- **Success criteria**: `--icf=safe` measurable size reduction ≥30 KB on the post-OPT-1 binary.
- **Effort**: XS.
- **Version**: v0.5.
- **Sources**: `carbon-ideas/features/performance/01-startup-and-binary.md§--gc-sections, --icf=safe, strip`. Agent B.

#### OPT-6. Build cache (Babel + DSL output)
- **Goal**: Cache DSL-pass output keyed by `blake3(source || dsl_plugin_version || dsl_spec_version || preset_options_hash)`. Filesystem-sharded.
- **Deliverables**: Per-module on-disk cache + in-memory LRU. Cache value = `{code, map, metadata: {externals, assets, imports, exports_signature}}` as bincode/MessagePack at `.carbon/cache/dsl/<key[0..2]>/<key>.bin`.
- **Success criteria**: 200-file warm rebuild ≤10 ms (vs 8–16 s cold). Edit-one-file ≤50 ms (vs ~12 s).
- **Effort**: S (1 week).
- **Version**: v0.5.
- **Sources**: `carbon-ideas/production/babel-and-modules/02-babel-migration-strategy.md§Caching`. Agent D.

#### OPT-7. MADV_POPULATE_READ / PrefetchVirtualMemory bytecode prefault
- **Goal**: After `init()`, on a worker thread prefault the bytecode region (Linux 5.14+ `MADV_POPULATE_READ` / Windows `PrefetchVirtualMemory` / macOS first-touch loop). Removes synchronous page-fault on first frame.
- **Deliverables**: ~30 LOC; per-platform cfg.
- **Success criteria**: 2–6 ms saved on first-frame cold cache.
- **Effort**: S.
- **Version**: v1.0.
- **Sources**: `carbon-ideas/features/performance/01-startup-and-binary.md§MADV_POPULATE_READ`. Agent B.

#### OPT-8. Investigate dropping Tokio from kernel
- **Goal**: Profile whether Tokio (~300–700 KB) is needed in `carbon-mini`. UI loop is event-driven via tao, not async-IO-bound.
- **Deliverables**: Tracy-driven profile of any tokio usage in mini. If only used for plugin-side IO (which moves to `carbon-net` plugin anyway), remove from mini; ship `tokio` only in plugins that need it.
- **Success criteria**: Either confirmed needed (with profile) or removed (with binary-size win documented).
- **Effort**: S investigate, M to remove if confirmed.
- **Version**: v0.5 (investigate), v1.0 (remove if confirmed).
- **Sources**: Agent B (this is an opportunity not in any source doc).

### 5.B — Security & capability model

#### SEC-1. Capability codegen + handle-id dispatch + per-realm tables
- **Goal**: Replace string-keyed capability dispatch with integer-indexed handle table; codegen from `#[command(capability=…, scope=…)]` annotations; generate manifest, TS client, sandbox profiles, threat-class annotations from one source.
- **Deliverables**:
  - Procedural macro `#[command]` with `capability="fs.read"`, `scope=ScopeSpec`, `threat_class="...""` arguments.
  - Codegen step emits: TS client bindings, Rust dispatcher with cap-token check, manifest entries, threat-model markdown lines.
  - Per-realm capability tables; integer cap IDs; bitset gate (~1 ns per check).
  - Glob-bound roots: paths canonicalised at grant; never re-resolved at use.
  - Lockfile: `carbon.permissions.lock` checked into VCS; PR diff shows capability deltas.
  - CI gate: refuses to build if live `@needs` set diverges from lock.
- **Success criteria**: A new plugin command with `#[command(capability="fs.read", scope=Paths(["./logs/**"]))]` autogenerates manifest entry, TS binding, cap check, threat-model line. Static analyser tool detects capability drift.
- **Effort**: L (5 weeks).
- **Priority**: **P0**.
- **Version**: v0.5 (collector + lockfile), v1.0 (CI gate + Doctor check + runtime enforcement).
- **Depends on**: PLG-1 (host v-table delivers capabilities).
- **Blocks**: SEC-2 (signing verifies grant-set), SEC-3 (sandboxing layers on cap tokens), DIST-1 (lockfile records permissions).
- **Sources**: `carbon-ideas/features/security/01-capability-model.md`; `carbon-ideas/features/architecture/12-permissions-and-security-arch.md§D-110-D-114`; `carbon-ideas/SDK/docs/02-permission-model.md`; `carbon-ideas/production/roadmap/04-capabilities-and-security.md`; `bad practises/07§2`, `bad practises/08§3`. Agents A, C, F all converged.

#### SEC-2. Plugin signing + load-time verification + loader hardening
- **Goal**: Verify ed25519 signature, sha256, ABI version, and anti-rollback counter *before* `dlopen`. Lock down platform loader.
- **Deliverables**:
  - Ed25519 signature in a `.carbon_sig` section of the dylib (or sidecar `.sig`); verified before `dlopen`.
  - sha256 of dylib bytes verified against the lockfile.
  - Anti-rollback counter stored in OS keychain (Linux secret-service / macOS Keychain / Windows DPAPI); refuse to load older than seen.
  - Windows: `LoadLibraryExW(LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)`.
  - Unix: clear `LD_PRELOAD` / `LD_LIBRARY_PATH` / `LD_AUDIT` / `DYLD_INSERT_LIBRARIES` in plugin spawn.
  - macOS: require Hardened Runtime + notarization.
  - Symbol-surface walker: reject plugins exporting more than `carbon_plugin_entry` (and stdlib init/fini) globally.
  - Hot reload disabled in `carbon build` release.
- **Success criteria**: A tampered plugin fails to load with a clear error. A downgrade attack fails. An extra-symbol plugin is rejected at install time. DLL-planting attack class closed on Windows.
- **Effort**: M (4 weeks).
- **Priority**: **P0**.
- **Version**: v1.0.
- **Depends on**: PLG-1 (single `carbon_plugin_entry`), PLG-4 (lockfile).
- **Sources**: `carbon-ideas/features/security/07-plugin-abi-security.md§Loader hardening, §Manifest verification before load, §Symbol surface, §Anti-revoke checks, §Hot reload`; `carbon-ideas/features/security/08-code-signing-and-boot.md§Internal signing layer, §Anti-rollback`. Agents C, F.

#### SEC-3. Hardened in-process tier + memory-safety basics
- **Goal**: Defense-in-depth for in-process plugins without process boundary.
- **Deliverables**:
  - mimalloc-secure as opt-in allocator for *plugin* threads (not the kernel; system allocator suffices given Rust safety).
  - Per-platform: Linux `PR_SET_NO_NEW_PRIVS` on plugin threads; Windows Job Object restrictions; macOS sandbox-init lite profile.
  - `setrlimit RLIMIT_CORE = 0` and `PR_SET_DUMPABLE = 0` to suppress coredump-leaks.
  - Cheap linker mitigations (RELRO + BIND_NOW + W^X + CFG + ASLR HE) — see OPT-5.
  - GWP-ASan probabilistic heap-canary in release (P3 within this epic; ship after crash-reporting pipeline lands).
- **Success criteria**: Plugin thread runs with `no_new_privs` on Linux; coredumps suppressed; cargo-fuzz on parsers (manifest, IPC, font, bytecode) passes a 24h soak.
- **Effort**: M (3 weeks excluding GWP-ASan).
- **Priority**: P1.
- **Version**: v1.0.
- **Sources**: `carbon-ideas/features/security/03-memory-safety.md`; `carbon-ideas/features/security/19-secrets-handling.md§Format-string and panic safety`. Agent C.

#### SEC-4. Constant-time crypto + secrets handling
- **Goal**: `secrecy::Secret<T>` newtype + `zeroize` on drop + clippy ban on `Debug` for secret types. OS keychain integration via `keyring-rs`. Constant-time crypto via `subtle::ConstantTimeEq`.
- **Deliverables**: `Secret<T>` wrapper used for any auth tokens, signing keys, update-channel secrets. Keychain integration for long-lived keys. Log redaction (paths, query strings, tokens).
- **Success criteria**: Static check (clippy lint) catches `format!("{:?}", secret)`. `secret.expose_secret()` is the only way to read the inner value.
- **Effort**: S–M.
- **Priority**: P0 (the discipline) / P1 (full integration).
- **Version**: v0.5 (newtype), v1.0 (keychain).
- **Sources**: `carbon-ideas/features/security/19-secrets-handling.md`; `carbon-ideas/features/security/15-side-channels.md§Constant-time`. Agent C.

#### SEC-5. Threat model committed to repo + quarterly review
- **Goal**: Document the actual threat model. v1 trust boundary: trusted developer + trusted plugins (signed). v1 *not in scope*: untrusted plugins, untrusted JS app code.
- **Deliverables**: `SECURITY.md` at repo root derived from `carbon-ideas/features/security/21-threat-models.md`; quarterly ambient-authority review documented in CONTRIBUTING.md.
- **Effort**: XS (one writing afternoon).
- **Priority**: P0.
- **Version**: v0.5.
- **Sources**: `carbon-ideas/features/security/21-threat-models.md`; `bad practises/07§18`. Agent C.

### 5.C — Plugin foundation

#### PLG-1. ABI consolidation to single `carbon_plugin_entry`
- **Goal**: Replace per-hook symbols (`carbon_plugin_register`, `_before_paint`, ...) with single `carbon_plugin_entry(host: *const CarbonHostV1, plugin_out: *mut CarbonPluginV1) -> i32` returning v-tables gated by `struct_size`.
- **Deliverables**:
  - `CarbonHostV1` struct frozen in `packages/carbon-sdk/include/carbon_plugin.h` containing: abi version, struct_size, plugin_name, host_version, permissions slice, config (msgpack value), runtime handle, spawn fn, emit fn, invoke (inter-plugin) fn, handle_register/release, log, metric_*, host_ctx.
  - `CarbonPluginV1` struct: abi_version, struct_size, userdata, *lifecycle (substruct: on_ready/suspend/resume/unload, persist_save/load), *commands, *events, init_error.
  - Migration path: ship `carbon_plugin_entry` as new optional symbol; host prefers it, falls back to per-hook symbols when not present. Remove fallback after one minor.
  - Rust SDK macro `#[carbon_plugin]` emits both for the migration window.
  - Integration test: load a plugin built against an *older* `struct_size` and confirm it still runs.
- **Success criteria**: 4 reference plugins (clipboard, image, audio, fast-math) migrate to `carbon_plugin_entry`; legacy fallback removable next minor without breaking them.
- **Effort**: M (3 weeks).
- **Priority**: **P0**.
- **Version**: v0.5 (ship alongside legacy), v1.0 (legacy removed).
- **Blocks**: PLG-2, PLG-3, PLG-7 (versioning), SEC-2 (signing depends on stable surface).
- **Sources**: `carbon-ideas/SDK/docs/01-plugin-abi.md§2-4, §7`. Agent F.

#### PLG-2. Permission model — structured kinds + named-bundle UX
- **Goal**: Replace `[plugins.<name>] capabilities = ["clipboard"]` strings with structured kinds (`fs.read: paths=[glob]`) declared in `plugin.toml`, granted in `carbon.toml`, with named-bundle UX layered over.
- **Deliverables**:
  - Closed kind set: `fs.read`, `fs.write`, `net.http`, `net.tcp`, `shell.spawn`, `clipboard.read`, `clipboard.write`, `notifications.post`, `os.info`, `rpc.call`, `events.emit_global`, `telemetry.emit`. Each with parameter shape.
  - `clipboard.read` parameterised by `types=[mime-glob]` (Tauri parity).
  - `plugin.toml [[permissions.required]] name = "..." kinds = [...]` schema validation in `carbon plugin check`.
  - Per-platform grants (`platforms = ["macos"]`).
  - Required vs optional distinction; runtime intersection delivered as opaque `Capabilities`.
  - Path canonicalisation at grant.
- **Success criteria**: 4 reference plugins declare structured permissions; `carbon plugin check` flags missing grants; misuse (`fs.read` outside granted glob) enforced at the host broker.
- **Effort**: L (5 weeks).
- **Priority**: **P0**.
- **Version**: v1.0.
- **Depends on**: PLG-1, SEC-1.
- **Blocks**: PLG-4 (lockfile records permissions), SEC-2.
- **Sources**: `carbon-ideas/SDK/docs/02-permission-model.md`; `carbon-ideas/_extracted/*/permissions/default.toml`; `carbon-ideas/production/tauri-reference/06-plugins-and-ipc.md`. Agent F.

#### PLG-3. Plugin hot reload (drop-state + Persist)
- **Goal**: `cargo build` in plugin folder triggers in-place reload without restarting `carbon-mini.exe`. Dev-mode only.
- **Deliverables**:
  - `notify-rs` watcher on `target/release/<plugin>.dll` with 250 ms debounce.
  - Copy-to-temp loader (Windows file-lock workaround): copy DLL to `%TEMP%/carbon-plugins/<nonce>/`; LoadLibraryEx from there; FreeLibrary + delete on unload.
  - Drain in-flight commands (cancellation tokens). Walk per-plugin handle table; call `vtable.free`. Then `dlclose`/`dlopen` new + call `entry` + `on_ready`.
  - 3-panic-in-60s quarantine rule; auto-restart with backoff.
  - **Phase 2:** `Persist` trait emitting `persist_save/load` v-table slots; bytes-stash by `(plugin_name, abi_version)` with magic-prefix schema match.
  - Production: cargo feature `hot-reload` defaults off in release builds (G20).
- **Success criteria**: Edit clipboard plugin → save → see new behaviour in <500 ms without app restart. App state (open windows, JS bundle's runtime state) preserved.
- **Effort**: M (3 weeks for drop-state) + M (3 weeks for Persist) = L total.
- **Priority**: P1 (huge dev-loop win).
- **Version**: v1.0 (drop-state), v1.x (Persist).
- **Depends on**: PLG-1.
- **Sources**: `carbon-ideas/SDK/docs/04-lifecycle-and-hot-reload.md`; `carbon-ideas/features/security/07-plugin-abi-security.md§Hot reload`. Agent F.

#### PLG-4. Plugin distribution v1 (URL+sha+git install)
- **Goal**: `carbon plugin install <path | URL | git>` works end-to-end. No registry, no marketplace.
- **Deliverables**:
  - Bundle format: signed tar containing `plugin.toml`, multi-platform dylibs (`linux-x86_64.so`, `linux-aarch64.so`, `macos-aarch64.dylib`, `macos-x86_64.dylib`, `windows-x86_64.dll`), README, LICENSE.
  - `carbon plugin install` from local path / URL+sha256 / git+rev.
  - `carbon-plugins.lock` recording url+sha256+abi+signature_pubkey+permissions for each installed plugin.
  - `carbon plugin sync` (CI parity) and `carbon plugin remove`.
  - ed25519 signature verification (publisher's key in `carbon.toml [publishers]` or system trust store).
  - Anti-rollback: per-plugin monotonic counter.
- **Success criteria**: Three external developers publish their own plugin via signed tar at a URL; an app developer installs each via `carbon plugin install`; lockfile reproducibly fetches the same artifact bytes on `carbon plugin sync`.
- **Effort**: L (6 weeks).
- **Priority**: P1.
- **Version**: v1.0.
- **Depends on**: PLG-1, PLG-2.
- **Blocks**: PLG-5 (registry index is a v1.5 layer over this).
- **Sources**: `carbon-ideas/production/runtime-v1/04-plugin-distribution.md` (stripped of registry); rejecting `carbon-ideas/production/babel-and-modules/04+05` npm-and-napi paths. Agent F.

#### PLG-5. Static-file registry index (v1.5)
- **Goal**: `carbon plugin install carbon-clipboard@^1.2` resolves through a static-file registry — no SaaS.
- **Deliverables**: JSON registry file (CDN-fronted directory, e.g. Cloudflare Pages) of name → versions → {url, sha256, signature, abi}. Per-publisher ed25519 key. CLI resolves through the index.
- **Success criteria**: Resolution + install in <2 seconds for a typical plugin.
- **Effort**: M (4 weeks).
- **Priority**: P2.
- **Version**: v1.5.
- **Sources**: agent F's distribution model.

#### PLG-6. Subprocess plugin tier (opt-in, v1.5)
- **Goal**: `isolation = "subprocess"` opt-in for known-untrusted plugins (image decoders, plugins parsing internet bytes). Process-level crash isolation.
- **Deliverables**:
  - Subprocess broker: forks a child, passes SHM-FD, capability set as serialized bitmap.
  - SPSC ring buffers (`rtrb` + `shared_memory`) for `commands` and `events`.
  - eventfd / NamedEvent / Mach semaphore for wakeups.
  - rkyv-based wire format on the ring (zero-copy decode).
  - Lifecycle parity: `on_ready/suspend/resume/unload` via the ring; **`before_paint`/`after_paint` NOT supported** — per-frame plugins must stay in-process.
  - Auto-restart with backoff on crash.
- **Success criteria**: `carbon-image` with `isolation = "subprocess"` passes its existing test suite at <10 µs added latency per call; a `panic!()` in the plugin doesn't kill `carbon-mini.exe`.
- **Effort**: XL (10 weeks).
- **Priority**: P2.
- **Version**: v1.5.
- **Sources**: `carbon-ideas/features/architecture/10-plugin-model.md§D-090`; `carbon-ideas/features/performance/06-ipc-and-plugin-boundary.md§The transports`. Agent F.

#### PLG-7. ABI versioning policy (enforced)
- **Goal**: Three independent axes — ABI version, wire version, SDK semver. Forward-compat through `struct_size`; one-minor compat-shim window after major bumps.
- **Deliverables**:
  - `requires_host_abi` field in `plugin.toml` with minor-level granularity.
  - Host advertises `abi_supported` range.
  - `carbon plugin check` blocks ABI-incompatible plugins before runtime.
  - One-minor compat-shim window policy documented in `STABILITY.md`.
  - Compat matrix in CHANGELOG.md updated each release.
- **Success criteria**: Plugin built against carbon-mini 0.5 (ABI 1) loads cleanly into 0.6 (ABI 1.2 additive) and 0.7 (ABI 2 with shim); refused with friendly error in 0.8 (shim removed).
- **Effort**: S (2 weeks).
- **Priority**: P0.
- **Version**: v0.5 (policy written), v1.0 (enforced at load).
- **Depends on**: PLG-1.
- **Blocks**: PLG-4 (distribution refuses ABI-incompatible plugins at install time).
- **Sources**: `carbon-ideas/SDK/docs/07-versioning.md`; `carbon-ideas/production/long-roadmap/06-cross-version-risks.md§1`. Agent F, agent G.

#### PLG-8. Resource handles (`Handle<T>` + leak detection)
- **Goal**: Plugins ship long-lived resources as opaque handles with TS-side `using` (TC39 dispose) for deterministic close.
- **Deliverables**:
  - `Handle<T>` Rust type emits wire shape `{"$h": <u64>, "$t": "<tag>"}`.
  - `host->handle_register/release` v-table entries.
  - Per-plugin handle table with type-tagged ID (top-16 plugin id, mid-16 type-tag, low-32 nonce).
  - TS runtime: `FinalizationRegistry` fallback + leak warnings.
  - `carbon dev --watch-handles` panel.
  - `[handles] max_live` / `warn_at` per plugin in `plugin.toml`.
- **Success criteria**: `carbon-fs` `watch_dir` returns `Handle<FileWatcher>`; TS `using w = await invoke(...)` closes deterministically; leaking >5 min prints warning.
- **Effort**: M (4 weeks).
- **Priority**: P2.
- **Version**: v1.0.
- **Depends on**: PLG-1.
- **Blocks**: PLG-3 (handles invalidate on hot reload).
- **Sources**: `carbon-ideas/SDK/docs/05-resource-handles.md`. Agent F.

#### PLG-9. Devtools metrics + handles panel (in plugin SDK)
- **Goal**: Plugin authors see counters, gauges, histograms, live handles, log stream.
- **Deliverables**:
  - SDK auto-emits `<plugin>.commands.invoked.total{cmd, result}`, `…duration_ms{cmd}`, `…handles.live{type}`.
  - `carbon dev --watch-handles` tree view.
  - Log records routed to devtools with span IDs.
  - Cardinality cap 256 distinct labels per name.
- **Success criteria**: Editing + exercising a plugin shows live metrics in devtools; metric overhead <1 µs per command invocation.
- **Effort**: M (4 weeks).
- **Priority**: P2.
- **Version**: v1.x.
- **Depends on**: PLG-1, DEV-1.
- **Sources**: `carbon-ideas/SDK/docs/06-devtools-integration.md`. Agent F.

### 5.D — CLI & build pipeline

#### CLI-1. Build pipeline simplification: drop preset-env / preset-typescript; ship build cache
- **Goal**: Babel runs only DSL visitors + preset-solid; Bun.build's transformer (SWC-class) handles TS strip + JSX desugar + downlevel + bundling. Build cache keys at the boundary.
- **Deliverables**:
  - Remove preset-env from babel config.
  - Remove preset-typescript from babel config.
  - Cache key: `blake3(source || dsl_plugin_version || dsl_spec_version || preset_options_hash)`.
  - Cache value at `.carbon/cache/dsl/<key[0..2]>/<key>.bin` includes `metadata.{externals, assets, imports, exports_signature}` for the incremental graph (CLI-2).
  - Update `cli/src/index.ts` to compose this pipeline.
- **Success criteria**: Cold rebuild on 200 files: 8–16 s → ~3–5 s. Warm rebuild (cache HIT): ~10 ms. Edit-one-file warm: ~50 ms.
- **Effort**: M (2 weeks).
- **Priority**: **P0**.
- **Version**: v0.5.
- **Sources**: `carbon-ideas/production/babel-and-modules/01-babel-where-time-goes.md`, `02-babel-migration-strategy.md`. Agent D.

#### CLI-2. Worker pool + signature-based incremental graph + reactive HMR
- **Goal**: Parallelise per-file transforms across workers; rebuild only consumers whose imported modules' *signatures* changed; preserve signal-graph attachments across HMR.
- **Deliverables**:
  - Bun's worker primitives sized at `availableParallelism()-1`, each worker holds warm Babel + Bun.build.
  - Module dep graph with `content_hash`, `output_hash`, `exports_signature` per node; on change, only signature-changed consumers rebuild.
  - `@parcel/source-map` (Rust-backed napi-rs) for sourcemap composition.
  - Reactivity-aware HMR: per-component structural-hash; matching → swap function bodies, preserve scope-graph attachments + node attachments. Fallback to module swap on structural change.
- **Success criteria**: 200-file rebuild: cold 1.5–2.5 s on 8 cores. Warm edit-function-body: <50 ms. UI iteration loop: 5 s → 200 ms with state preservation.
- **Effort**: L (5 weeks parallelism + graph) + M (2 weeks HMR) = L total.
- **Priority**: P1.
- **Version**: v1.0.
- **Sources**: `carbon-ideas/production/babel-and-modules/03-babel-incrementality.md`; `carbon-ideas/features/architecture/09-dsl-and-build-pipeline.md§D-083`. Agent D.

#### CLI-3. Type generation `plugin.toml → .d.ts` + tsserver plugin + diagnostics engine
- **Goal**: One source-of-truth type generator for plugin commands, events, config schema. tsserver plugin in VS Code extension provides autocompletion + permission-drift diagnostics.
- **Deliverables**:
  - `carbon plugin sync` walks every `plugins/<name>/plugin.toml` + `syn` (Rust) or Zig reflection of source; maps types via fixed table to TypeScript; emits `.carbon/types/plugins/<name>.d.ts`.
  - tsconfig path-mapping wires it up.
  - tsserver plugin intercepts language service for `nativeFn`/`@needs` autocomplete + drift diagnostics.
  - **Critical**: the diagnostics engine is one library called from Babel, tsserver, LSP, and CI lint. ESLint made the opposite mistake.
  - Standalone LSP (Helix/Zed/Neovim) wraps the same engine in v1.x.
  - Trigger points: `dev` start, on `plugin.toml` change, at `build`, optional pre-commit hook.
- **Success criteria**: New plugin author writes a command in `plugin.toml`; types appear in IDE within 200 ms; misspelt cap names show squiggle.
- **Effort**: L (6 weeks for typegen + tsserver + shared engine; +3 weeks LSP).
- **Priority**: **P0** (typegen + tsserver), P1 (LSP).
- **Version**: v0.5 (typegen + Babel-checked drift), v1.0 (tsserver + permission-drift in editor), v1.x (LSP).
- **Sources**: `carbon-ideas/DSL/docs/03-type-generation.md`; `carbon-ideas/production/ecosystem/03-language-tooling.md`. Agents D, E, G.

#### CLI-4. Core CLI command surface for v1.0
- **Goal**: Ship the non-negotiable 10-command set: `create`, `dev`, `build`, `info`, `doctor`, `signer {generate,sign,verify}`, `publish app`, `plugin {create,add,sync,build}`, `bundle`, `icon`. Plus `--json` and `--no-color` global flags.
- **Deliverables**:
  - Existing TS+Bun pipeline grows the Rust shim into a Rust CLI shell handling ops surface (signer, publish, icon, bundle, doctor) — keeps TS+Bun for build (Babel + Bun.build).
  - `info` reports OS, version, toolchains, plugins, abi version.
  - `doctor` is exhaustive: cargo, node, pnpm, zig (toolchain), signtool / codesign / notarytool, WiX, NSIS, appimagetool, code-signing certs, updater key, config schema, `@needs` ⊆ lockfile. Non-zero exit on FAIL, never auto-downloads.
  - `signer` is minisign-compatible (so `minisign(1)` cross-verifies).
  - `bundle` re-runs only the bundler step on a compiled binary (CI matrix split).
  - `publish app` produces `latest-{channel}.json` + signed archive + uploads via S3/R2/GCS/fs backend.
  - `plugin create` scaffolds Rust plugin (Zig in v1.1).
  - `icon` generates ICO/ICNS/PNG sets from one source.
- **Success criteria**: counter-app survives the loop on Windows, macOS, Linux from a clean machine in <5 min after `doctor` passes.
- **Effort**: L (8 weeks).
- **Priority**: **P0**.
- **Version**: v0.5 (basic), v1.0 (full polish).
- **Sources**: `carbon-ideas/production/runtime-v1/01-cli-commands.md`; `carbon-ideas/production/runtime-v1/06-polish-checklist.md`; `carbon-ideas/production/tauri-reference/02-cli-reference.md`. Agent G.

#### CLI-5. Asset pipeline
- **Goal**: Compile-time content-addressed asset bundling.
- **Deliverables**:
  - `asset("./logo.png")` resolves at build: stat → read → BLAKE3-128 hex16 → record in `BuildContext.assets` → rewrite to `__asset("a3f9c1b2d4e5f607")`.
  - MIME sniffed from first 16 bytes (8-format magic table).
  - Bundle layout: `dist/assets/<hash>.<ext>` + `.assets.json` manifest.
  - Runtime resolves hash → `mmap`'d region.
  - Refuse assets >16 MB with clear error.
  - Cache key (CLI-1) records asset deps in `metadata.assets`.
- **Success criteria**: `asset()` typo at build-time is a clear error pointing to source line. Same image used twice has one entry in bundle.
- **Effort**: S (already mostly implemented in `carbon-ideas/DSL/babel-plugin/src/asset-graph.ts`).
- **Priority**: P0 (within DSL-1).
- **Version**: v0.5.
- **Sources**: `carbon-ideas/DSL/docs/06-asset-pipeline.md`; `carbon-ideas/features/architecture/18-asset-pipeline.md§D-170-D-173` (subset only). Agent D.

### 5.E — DSL & framework

#### DSL-1. DSL subset — kill preprocessor, kill `draw`/`on`/keyword forms
- **Goal**: Eliminate the textual preprocessor. Replace keyword-form constructs with idiomatic TS shapes (decorators, JSDoc tags, function calls). Preserve the 5 load-bearing analyses.
- **Deliverables**:
  - **Keep:** `@needs(...)` (TC39 decorator), `asset("./...")` (literal-string call recognised by visitor), `using` (TC39 standard, no transform).
  - **Replace:** `worker fn render(...)` → `const render = workerFn(function render(...) { ... })`; visitor inspects calls.
  - **Replace:** `native fn x = a.b` → typed `import { x } from "@plugins/a"` driven by type generator (CLI-3); zero DSL syntax.
  - **Replace:** `native signal x = a::b` → `nativeSignal<T>("a::b", initial)`.
  - **Replace:** `on a.b (p) { ... }` → `onEvent("a.b", (p) => { ... })`.
  - **Drop:** `draw F(...)` blocks. Keep the runtime op-list as a plain API: `createDrawList(($) => { $.rect(...); $.text(...) })`. Compile-time JSX/await/signal-read rejection becomes a lint rule.
  - **Drop:** the textual preprocessor entirely (no labelled-statement abuse, no per-build aggregation singleton).
- **Success criteria**: All current DSL examples migrate to the subset. The Babel pipeline is fully AST-level. SWC/Oxc port path is unblocked.
- **Effort**: M (3 weeks migration + visitor work).
- **Priority**: **P0**.
- **Version**: v0.5.
- **Sources**: `carbon-ideas/DSL/docs/01-syntax.md`, `02-compilation.md`, `04-permissions.md`, `06-asset-pipeline.md`, `07-worker-boundary.md`, `08-draw-blocks.md`. Agents D, E (independently converged).

#### FRAME-1. Solid extensions (cherry-pick Char wins)
- **Goal**: Layer Char-spec wins onto Solid as a `solid-carbon-runtime` extension package; do NOT replace Solid.
- **Deliverables**:
  - **Lane-aware scheduler integration**: Solid's scheduler isn't lane-aware; add input/default/idle/post-layout lanes via a wrapper.
  - **Per-style-key bind layer** (`bindStyle`) — splits effect re-runs to specific style keys.
  - **`useBox` / `useMeasured` post-layout signal pattern** — opt-in observers fed from layout lane.
  - **`nativeSignal` first-class with coalesce policy** (`latest`/`all`/`throttle`).
  - **Scope-tree generality**: app/component/frame/pass/gesture scopes for DSL `using`/draw/gesture support.
  - Optional: `<VirtualFor>` primitive from day one (large lists are P1).
- **Success criteria**: Cross-window state, opt-in proxy stores, post-layout-lane API all available without changing Solid imports.
- **Effort**: M–L (4–6 weeks).
- **Priority**: P1.
- **Version**: v1.0.
- **Sources**: `carbon-ideas/framework/docs/00-12` cherry-picked. Agent A.

#### FRAME-2. Cross-thread signals + per-vsync drain
- **Goal**: Plugin-thread signal writes propagate to UI without flooding; collapse N writes/frame to 1.
- **Deliverables**:
  - MPSC channel + atomic cell from plugin thread → UI; drained at frame start with dedup.
  - Coalesce-by-signal-id back-pressure on plugin event queues.
  - Per-vsync snapshot drain + 3 lanes (input/default/idle).
- **Success criteria**: 60 sysinfo updates/s collapse to 1/frame; UI thread idle when stable.
- **Effort**: M (3 weeks).
- **Priority**: P1.
- **Version**: v1.0.
- **Depends on**: FRAME-1.
- **Sources**: `carbon-ideas/features/architecture/06-reactivity-and-scheduling.md§D-054`; `carbon-ideas/framework/docs/08-native-signals.md`. Agent A.

### 5.F — Production polish & distribution

#### DIST-1. Code signing + simple Ed25519 updater + A/B rollback
- **Goal**: Distribution is impossible without it. Tauri-shape ed25519 signed manifest + signed archive + per-OS swap + A/B partition + crash-counted auto-rollback.
- **Deliverables**:
  - Per OS: signtool + signCommand passthrough (Azure Key Vault / DigiCert KeyLocker / SignPath); codesign bottom-up + notarytool poll-and-staple in separate CI job; GPG-detached on Linux + AppImage zsync sidecars.
  - `latest-{channel}.json` Tauri-compatible manifest.
  - In-app updater client: poll → verify ed25519 → download archive → verify sha256 → OS-specific swap (`MoveFileEx` Windows, `NSFileCoordinator` macOS, `execve` Linux AppImage; `.deb`/`.rpm` defer to system pkg mgr).
  - JS API: `update.check()/download()/applyAndRestart()`.
  - A/B partition + crash-counted auto-rollback (refuse if first-N launches crash).
  - Stop-list endpoint that can refuse a known-bad version.
  - Per-user installs by default (NSIS); updater never assumes admin.
  - Updater key rotation: `latest.json` carries `keyring`; clients accept any key in current validity window.
- **Success criteria**: A clean install + auto-update cycle on Windows/macOS/Linux survives a "publish a known-bad version, watch rollback" scenario.
- **Effort**: L (8 weeks).
- **Priority**: **P0**.
- **Version**: v1.0.
- **Sources**: `carbon-ideas/production/runtime-v1/03-publish-and-updater.md`; `carbon-ideas/production/tauri-reference/04-updater.md`, `07-signing-and-notarization.md`; `bad practises/06§5,§6,§7,§8,§9,§10,§11`. Agents C, G.

#### DIST-2. Reproducible builds + symbol upload
- **Goal**: Without reproducible builds, crash dumps are useless and supply-chain auditing is theatre.
- **Deliverables**:
  - `rust-toolchain.toml` pinning, `--remap-path-prefix`, deterministic timestamps, vendored sensitive deps.
  - dSYM/PDB → symbol server keyed by build ID.
  - `cargo-cyclonedx` SBOM emitted per release.
  - cargo-deny + cargo-audit + cargo-vet for sensitive crates in CI.
  - npm `ignore-scripts=true` + CI runners network-restricted for Cargo build.rs.
- **Success criteria**: Two builds of the same commit on different machines produce bit-identical artifacts (modulo signatures).
- **Effort**: M (3 weeks).
- **Priority**: P1.
- **Version**: v1.0.
- **Sources**: `bad practises/06§12`; `carbon-ideas/features/security/04-supply-chain.md`. Agent C.

#### DIST-3. cargo-zigbuild hermetic cross-build
- **Goal**: Cross-compile carbon-mini + plugins to Linux/macOS/Windows from any host. Largest CI cost reducer.
- **Deliverables**:
  - `zig` added to CLI toolchain detection (`doctor`).
  - `cargo-zigbuild` integrated into the CLI's build pipeline.
  - Cross-target tests in CI matrix.
  - Note: GUI signing must still happen on each target's native host (Windows/macOS); cross-build covers compilation only.
- **Success criteria**: Linux CI runner produces signed-ready Windows + macOS + Linux artifacts in one job.
- **Effort**: S (1 week).
- **Priority**: P1.
- **Version**: v1.0.
- **Sources**: `bad practises/06§1`. Agent E.

#### DIST-4. Per-OS bundle formats
- **Goal**: Native installers per OS that Just Work.
- **Deliverables**:
  - Windows: NSIS per-user (default) + MSI per-machine (enterprise). WiX 4/5 (not 3).
  - macOS: `.app` + `.dmg`.
  - Linux: AppImage + `.deb` (Debian/Ubuntu).
  - Defer: MSIX, RPM, Flatpak, Snap.
- **Success criteria**: Each format installs cleanly on its OS, integrates with system facilities (Start Menu, Spotlight, Activities), uninstalls cleanly.
- **Effort**: L (6 weeks).
- **Priority**: P0.
- **Version**: v0.5 (one format per OS unsigned), v1.0 (full P0 set, signed).
- **Sources**: `carbon-ideas/production/runtime-v1/01-cli-commands.md§carbon build --bundle`; `bad practises/06§3,§4`. Agent G.

#### DIST-5. Crash handling + minidumps + log rotation + miette errors
- **Goal**: Production-quality error reporting and diagnostics.
- **Deliverables**:
  - `minidump-writer` for engine; Rust panic hook; SetUnhandledExceptionFilter / sigaction; per-plugin handlers.
  - `tracing-appender::rolling::daily` + OS-conventional state-dir paths.
  - `miette`-style structured errors with `Cnnnn` codes, source spans, `--json` output.
  - Each error code links to a remediation page.
  - PR template + remediation pages live in repo.
- **Success criteria**: Any panic on any thread produces a `.dmp` + sanitised JSON sidecar, never lost to stderr only. Errors link to fixable docs.
- **Effort**: M (4 weeks).
- **Priority**: P0 (logs + errors), P1 (minidumps).
- **Version**: v0.5 (logs + error codes), v1.0 (minidumps + symbol server + full coverage).
- **Sources**: `carbon-ideas/production/runtime-v1/06-polish-checklist.md§Crash handling, §Log rotation, §Error formatting`. Agent G.

#### DIST-6. Performance baselines + CI guards
- **Goal**: Track cold-start, first-paint, idle CPU, idle memory, FFI p99, reactive update p99 per release; PR fails on >10% regression.
- **Deliverables**:
  - Fixed CI runner with deterministic config.
  - Targets: cold-start <300 ms, first-paint <500 ms, idle CPU <0.5%, idle memory <80 MB RSS, FFI <500 µs p99, reactive update <16 ms p99.
  - Tracy traces archived per release for diff.
- **Success criteria**: Regression PRs caught and rejected before merge.
- **Effort**: M (3 weeks).
- **Priority**: P1.
- **Version**: v0.2 (numbers tracked), v0.5 (gate on cold-start + FFI), v1.0 (full matrix gate).
- **Depends on**: OPT-2 (Tracy).
- **Sources**: `carbon-ideas/production/runtime-v1/06-polish-checklist.md§Performance baselines`. Agent G.

### 5.G — Stdlib & ecosystem

#### STDLIB-1. v1 stdlib (Layout, Form, Navigation, virtualised List, Theming)
- **Goal**: Ship the minimum component set every desktop app needs.
- **Deliverables**: Layout primitives (Stack/Grid/Split), Form (Input/Select/Checkbox/Radio/Slider), Navigation (Router + nav patterns), `<VirtualFor>` virtualised list, Theming tokens with `prefers-color-scheme` + light/dark/system.
- **Success criteria**: Counter-app + Dashboard examples build with stdlib only, no external libs.
- **Effort**: L (6 weeks).
- **Priority**: P0.
- **Version**: v0.5 (Layout + Form + Theming), v1.0 (Navigation + virtualised List).
- **Sources**: `carbon-ideas/production/long-roadmap/01-v1.md§Stdlib v1`. Agent G.

#### STDLIB-2. First-party plugin set
- **Goal**: 10 first-party plugins covering the 80% of desktop app needs.
- **Deliverables (v1.0)**: `@carbon/plugin-fs`, `-http`, `-dialog`, `-clipboard`, `-updater`, `-tray`, `-menu`, `-notifications`, `-shell`, `-sqlite`. Each: standalone repo / signed bundle / capability declarations / tests / docs.
- **Effort**: L (10–12 weeks across all 10).
- **Priority**: P0 (first 5), P1 (next 5).
- **Version**: v0.5 (5 plugins), v1.0 (10 plugins).
- **Sources**: `carbon-ideas/production/v2/11-ecosystem-maturity.md§11.2`. Agent G.

#### A11Y-1. AccessKit accessibility tree
- **Goal**: Build accessibility tree alongside scene tree from the start; AccessKit plumbs to UIA / NSAccessibility / AT-SPI.
- **Deliverables**:
  - Every stdlib component declares semantic role + name + state.
  - AccessKit tree updates ride the same scheduler lane as paint.
  - `accesskit_winit` / `accesskit_macos` / `accesskit_unix` integration.
  - WCAG 2.1 AA tests for stdlib components.
- **Success criteria**: VoiceOver / NVDA / Orca read the counter-app correctly. AX assertions in test suite pass.
- **Effort**: L (8 weeks).
- **Priority**: P1.
- **Version**: v1.0 (Layout/Form components AX-correct), v2 (full stdlib).
- **Sources**: `carbon-ideas/findings/02§8`; `bad practises/03§4`. Agent A.

#### TEXT-1. Real text shaping (rustybuzz + cosmic-text + icu_bidi)
- **Goal**: IME / CJK / RTL / font fallback. Without this, ~25% of users can't use carbon apps.
- **Deliverables**:
  - rustybuzz (~400 KB pure-Rust port of HarfBuzz) for shaping.
  - cosmic-text or parley for line layout.
  - `icu_bidi` for bidirectional text.
  - Per-script font fallback chain.
  - Font subsetting at build time.
  - Standalone `carbon-text` crate to keep the kernel binary lean.
- **Success criteria**: Korean / Arabic / Hebrew / mixed-LTR-RTL text renders correctly with IME composition.
- **Effort**: L (8 weeks).
- **Priority**: P0 (the biggest hidden engineering bill).
- **Version**: v1.0.
- **Sources**: `carbon-ideas/findings/02§6`; `bad practises/03§10`. Agent A.

#### TEST-1. Headless mode + SSIM golden-bank tests
- **Goal**: Pixel-diff CI with SSIM tolerance. Free given tiny-skia is CPU-rasterized.
- **Deliverables**:
  - `OffscreenWindow` API: a Window whose surface is a buffer, not a swapchain.
  - `carbon-render-snapshot` crate: render to PNG, compare via SSIM against golden bank.
  - Bundled fixed font set so renders are deterministic.
  - Per-OS goldens for the 5% of cases where platform compositing differs.
  - `carbon-plugin-test` mock host for plugin authors.
- **Success criteria**: Render snapshot test catches 90% of paint regressions in CI.
- **Effort**: M (4 weeks).
- **Priority**: P1.
- **Version**: v1.0.
- **Sources**: `carbon-ideas/features/architecture/20-testing-and-validation.md§D-190-D-192`; `bad practises/01§12`. Agent A.

### 5.H — Devtools & language tooling

#### DEV-1. Devtools (4 panels) + CDP-shaped wire protocol
- **Goal**: Scene-graph inspector + reactivity inspector + IPC log + frame profiler. JSON-RPC over WebSocket using CDP shape.
- **Deliverables**:
  - `carbon dev --inspect` ws server.
  - Domains: `Runtime`, `Reactivity`, `SceneGraph`, `IPC`, `Frame`.
  - Inspector app dogfooded in carbon (Solid + JSX + tiny-skia).
  - **Defer to v2**: time-travel, scene-graph diff over time, GPU memory integration, remote SSH inspection.
  - **Critical**: commit to CDP shape now even if Carbon-specific domains only — opens the door for Chrome DevTools attach in v2 at zero cost later.
- **Success criteria**: Edit→inspect→fix loop works for the kitchen app on all three OSes.
- **Effort**: L (8 weeks).
- **Priority**: P0.
- **Version**: v1.0 (4 panels + Carbon-specific CDP domains), v2 (Chrome DevTools attaches).
- **Sources**: `carbon-ideas/production/ecosystem/01-devtools.md`; `carbon-ideas/production/v2/06-devtools-v2.md`; `carbon-ideas/production/v2/10-standards-and-interop.md§CDP`. Agent G.

#### DEV-2. Vitest environment + golden-image + plugin mocking + E2E
- **Goal**: Build *on top of* Vitest, do not fork.
- **Deliverables**:
  - Vitest custom environment for carbon JS apps.
  - Component testing API (`render(<App />)` returning a tree handle).
  - Plugin/FFI mocking (`mockPlugin("clipboard", { read: async () => "..." })`).
  - Golden-image testing with bundled fixed font set.
  - Basic E2E driving the engine via the inspector protocol (DEV-1).
- **Success criteria**: Reference apps reach 80%+ statement coverage with unit + component + E2E mix.
- **Effort**: L (6 weeks).
- **Priority**: P0.
- **Version**: v0.5 (env + component + plugin mocks), v1.0 (goldens + basic E2E), v1.x (Windows goldens + AX assertions).
- **Sources**: `carbon-ideas/production/ecosystem/02-testing.md`. Agent G.

### 5.I — Documentation

#### DOC-1. Docs site + 3 templates + tutorial + plugin author guide
- **Goal**: A new user can ship a notarized macOS DMG + signed Windows installer in a 10-page tutorial.
- **Deliverables**:
  - Astro+MDX docs site.
  - 10-page tutorial (zero → distributable signed app).
  - CLI reference auto-generated from clap.
  - Plugin author guide with ABI compatibility matrix.
  - `carbon plugin create --use-rust` scaffold.
  - 3 templates: minimal, with-plugin, devtool-app.
  - "Compared to Tauri" page (honest about Carbon's weaknesses).
  - Threat model document linked from security section.
  - Basic in-browser playground that runs Char on Skia-WASM (smoke test).
- **Success criteria**: External developer follows tutorial and ships a signed app in ≤2 hours.
- **Effort**: L (8 weeks).
- **Priority**: P0.
- **Version**: v0.5 (tutorial + reference + 3 templates + docs site), v1.0 (full set + basic playground).
- **Sources**: `carbon-ideas/production/runtime-v1/06-polish-checklist.md§Documentation deliverables`; `carbon-ideas/production/ecosystem/09-docs-playground-scaffolding.md`. Agent G.

---

## 6. Version-by-version timeline

The table below maps every epic to its target version. **v0.5** is the production-shippable internal tool. **v1.0** is the GA where Tauri evaluators stop bouncing off. **v1.x** is the cleanup. **v2** is what carbon-native is *for*. **v3** is "only if reality demands it." Anything past v3 doesn't exist.

| Epic | v0.2 (1–3 mo) | v0.5 (3–6 mo) | v1.0 (6–12 mo) | v1.x (12–18 mo) | v2 (18–30 mo) | v3+ |
|---|---|---|---|---|---|---|
| **OPT-1** Extract wgpu/audio/image to plugins | start | ship | — | — | — | — |
| **OPT-2** Tracy + mimalloc | ship | — | — | — | — | — |
| **OPT-3** Damage skip | — | ship | — | — | — | — |
| **OPT-4** Subtree damage cache + scene-graph flattening | — | — | ship | — | — | — |
| **OPT-5** Linker hardening (`--icf=safe`) | — | ship | — | — | — | — |
| **OPT-6** Build cache | — | ship | — | — | — | — |
| **OPT-7** MADV_POPULATE_READ prefault | — | — | ship | — | — | — |
| **OPT-8** Investigate dropping Tokio from kernel | — | investigate | remove if confirmed | — | — | — |
| **SEC-1** Capability codegen + handle-id | — | collector + lock | enforced + Doctor | — | per-window scoping | macaroon delegation if needed |
| **SEC-2** Plugin signing + loader hardening | — | — | ship | — | Sigstore keyless OIDC | — |
| **SEC-3** Hardened in-process tier | — | — | ship | GWP-ASan | — | — |
| **SEC-4** Constant-time crypto + Secret newtype | — | newtype + clippy ban | keychain integration | — | — | — |
| **SEC-5** Threat model + quarterly review | — | ship | — | — | — | — |
| **PLG-1** ABI consolidation `carbon_plugin_entry` | — | ship alongside legacy | legacy removed | — | — | — |
| **PLG-2** Permission kinds + named bundles | — | — | ship | — | per-window | — |
| **PLG-3** Hot reload (drop-state then Persist) | — | — | drop-state | Persist | — | — |
| **PLG-4** Distribution v1 (URL+sha+git) | — | — | ship | — | — | — |
| **PLG-5** Static-file registry index | — | — | — | ship | — | — |
| **PLG-6** Subprocess plugin tier opt-in | — | — | — | ship | — | — |
| **PLG-7** ABI versioning policy | — | written | enforced | — | — | — |
| **PLG-8** Resource handles | — | — | ship | — | — | — |
| **PLG-9** Devtools metrics in SDK | — | — | — | ship | — | — |
| **CLI-1** Drop preset-env/preset-typescript + cache | — | ship | — | — | — | — |
| **CLI-2** Worker pool + incremental graph + reactive HMR | — | — | ship | — | — | — |
| **CLI-3** Type generation + tsserver plugin | — | typegen | tsserver + drift | standalone LSP | — | — |
| **CLI-4** Core CLI command surface (10 verbs) | start | basic | full polish | — | — | — |
| **CLI-5** Asset pipeline | — | ship | — | — | — | — |
| **DSL-1** DSL subset (kill preprocessor) | — | ship | — | — | — | — |
| **FRAME-1** Solid extensions | — | — | ship | — | — | — |
| **FRAME-2** Cross-thread signals + per-vsync drain | — | — | ship | — | — | — |
| **DIST-1** Code signing + Ed25519 updater + A/B rollback | — | sign step exists | full pipeline | bsdiff/zstd delta + rollouts | TUF if asked, MDM, MSIX | — |
| **DIST-2** Reproducible builds + symbol upload | — | — | ship | — | — | — |
| **DIST-3** cargo-zigbuild cross-build | — | — | ship | — | — | — |
| **DIST-4** Per-OS bundle formats | — | unsigned | full P0 set signed | MSIX, RPM | Flatpak/Snap | — |
| **DIST-5** Crash handling + miette errors | logs | rotation + codes | minidumps + symbols | — | — | — |
| **DIST-6** Perf baselines + CI guards | numbers tracked | gate cold-start + FFI | full matrix gate | — | — | — |
| **STDLIB-1** v1 stdlib | — | Layout+Form+Theming | full set | a11y polish | RichText, Table, DnD, ScrollLinked | — |
| **STDLIB-2** First-party plugin set | — | 5 plugins | 10 plugins | hardening | full 15-plugin set | — |
| **A11Y-1** AccessKit | — | — | stdlib AX-correct | — | full stdlib AX | — |
| **TEXT-1** Real text shaping | — | — | ship | — | — | — |
| **TEST-1** Headless + SSIM golden | — | — | ship | Windows goldens, AX assertions | — | — |
| **DEV-1** Devtools + CDP shape | — | scene-graph picker | 4 panels + CDP skeleton | — | time-travel + Chrome DevTools attach | remote SSH if enterprise |
| **DEV-2** Vitest + goldens + E2E | — | env + component | goldens + E2E | Windows + AX | — | — |
| **DOC-1** Docs + templates + tutorial | tutorial draft | docs site + 3 templates | + basic playground | + migrate-from-tauri | scene-graph live editor | — |

**Net shape:** 12 epics ship by v0.5 (the production-shippable internal tool). 27 epics shipped or substantially advanced by v1.0 (the GA). The remainder is v1.x stabilisation + v2 expansion.

---

## 7. Killed for good (with rationale)

The docs propose many features. These are explicitly NOT on the roadmap, with one-line reasons. Each has been weighed and rejected.

### Architecture / framework
- **DOM-less React/Vue/Svelte/Preact/Lit adapters** (`carbon-ideas/findings/03`). 6–12 person-months for a multi-framework promise that contradicts G5. Solid-only is the explicit promise. (Agent A)
- **Char framework as a Solid replacement** (`carbon-ideas/framework/docs/00-12`). 3–6 person-months for a 10–20% delta. Cherry-pick 5 wins as Solid extension instead (FRAME-1). (Agent A)
- **Cassowary constraint solver layout** (`carbon-ideas/features/architecture/07§D-065`). Slower than Flex, harder to debug. Taffy is enough. (Agent A)
- **Cross-process IPC stack** (shm rings + Mach + MessagePack + rkyv codec tiers + io_uring) (`carbon-ideas/features/architecture/11`). Solving a problem we don't have — plugins are in-process. (Agent A)
- **Storage and networking inside the kernel** (`carbon-ideas/features/architecture/13, 14`). Each violates the 1.5 MB budget on its own. Ship as plugins. (Agent A, decision 2.9)
- **Renderer adapter trait abstracting tiny-skia** (`carbon-ideas/findings/02§7,8`). YAGNI for v0.1; tiny-skia is the choice. (Agent A)
- **Watchdog supervisor + Crashpad in v0.1** (`carbon-ideas/features/architecture/02§D-020`). 2 MB resident process; v2 territory. v1: panic=abort + tracing-to-rotating-file. (Agent A)
- **WASM plugin tier in v0.1** (`carbon-ideas/features/architecture/02§D-021`). Wasmtime is ~3–8 MB, bigger than the kernel. v2 only if marketplace lands. (Agent A, F)

### Performance / engine
- **Swap QuickJS → V8 / Hermes / JSC / SpiderMonkey** (`carbon-ideas/features/performance/05`, `12§JS engine`). V8 is 50 MB, 33× our entire target. Hermes breaks the bytecode pipeline. We have no measurement justifying any swap. (Agent B)
- **Swap tiny-skia → Vello / Impeller** (`carbon-ideas/features/performance/12§Renderer`). Vello is wgpu-based (would re-add the wgpu we just extracted). Impeller is Flutter-bound. Both wrong. (Agent B)
- **Swap Rust → Zig host** (`carbon-ideas/features/performance/12§Host language`). Doc itself says "stay" until Zig 1.0 + ecosystem catches up. (Agent B)
- **V8 startup snapshot** (`carbon-ideas/production/v2/01-performance.md§1.5`). Stack mismatch — we use QuickJS, not V8. Delete from v2 doc. (Agent B)
- **AVX-512 / SVE / hand-rolled SIMD intrinsics** (`carbon-ideas/features/performance/03§Vectorization`). Doc itself defers; no CPU-bound code merits it. (Agent B)
- **Software prefetch hints** (`carbon-ideas/features/performance/03§Hardware prefetching`). Doc says "rarely a win." (Agent B)
- **NUMA awareness, huge pages on small JS heaps** (`carbon-ideas/features/performance/02§NUMA, §Page sizes`). Doc itself says "irrelevant on a typical user laptop." (Agent B)
- **io_uring file IO** (`carbon-ideas/features/performance/09§Async file IO`). Doc says "rarely meaningful" for app workloads. Tokio thread pool fine. (Agent B)
- **O_DIRECT** (`carbon-ideas/features/performance/09§Direct IO — the trap`). Guardrail; never use. (Agent B)
- **UPX binary compression** (`carbon-ideas/features/performance/01§The UPX trap`). Defeats demand paging; AV flags it. Never. (Agent B)
- **Custom layout engine, custom thread pool, custom HTTP client, hand-rolled lock-free hashmap** (`carbon-ideas/features/performance/12`). Use Taffy, dashmap, hyper, parking_lot. (Agent B)

### Security
- **Tier 3 microVM plugin sandbox (Firecracker / Hyper-V)** (`carbon-ideas/features/security/02§Tier 3`). 50–200 MB RAM per plugin. Wrong product. (Agent C)
- **Full TUF 5-role offline-root update infrastructure** (`carbon-ideas/features/architecture/15§D-140`). Multi-year operational practice. Tauri-shape ed25519 is correct for v1. (Agent C, G)
- **Hardware attestation flows: App Attest, DeviceCheck, TPM AIK quotes, Play Integrity** (`carbon-ideas/features/security/09, 17`). Enterprise/DRM territory; no Tauri/Electron alternative ships this. (Agent C)
- **Formal verification of capability core in Verus / EverParse-generated IPC parser / HACL\* migration** (`carbon-ideas/features/security/16`). Multi-decade research. cargo-fuzz on a hand-written canonical decoder gets 90% of the value at 5% of the cost. (Agent C)
- **Per-record encrypted storage with crypto-shred** (`carbon-ideas/features/security/11`). carbon-native has no user-data API yet. Feature search. (Agent C)
- **Anti-debug, anti-VM, integrity-timer loops, virtual-machine obfuscators, application-level self-hashing** (`carbon-ideas/features/security/17`). Theatre. The doc itself agrees. (Agent C, G67)
- **Spectre/Meltdown family mitigations in carbon-mini** (`carbon-ideas/features/security/15§Spectre family`). OS handles these. Out of scope. (Agent C)
- **Rowhammer, MDS, ZombieLoad mitigations in userspace** (`carbon-ideas/features/security/15`). ECC RAM and kernel mitigations handle. The doc itself says "do not over-rotate." (Agent C)
- **Most of `13-renderer-security.md`** — written assuming Skia/HarfBuzz/FreeType. tiny-skia + fontdue are memory-safe Rust. Sandboxed image-decode worker process, GPU process isolation, memory-safe font parser migration: all not applicable. Keep only the universally applicable items (bound image dimensions, strip EXIF, single bundled font, refuse unused codec types). (Agent C)
- **Cedar, Rego, Biscuit, OSO Polar, Casbin, SpiceDB, XACML for permissions**. The `@needs` string grammar is sufficient. Cedar is the right answer at 1000+ plugins; we're nowhere near. (Agent E)
- **`Macaroon`/`Biscuit` attenuable delegation in v1** (`carbon-ideas/features/security/01§Make capabilities attenuable`). Premature. v2 if multi-vendor plugins become a thing. (Agent C)

### Plugin architecture
- **C# plugin tier** (`carbon-ideas/_extracted/cpp-zig-csharp/my-plugin-csharp/`). NativeAOT minimum 5–15 MB per plugin = 3–10× the kernel. (Agent F)
- **Go plugin tier** (`carbon-ideas/_extracted/ts-and-go/my-plugin-go/`). Runtime conflict on Linux when 2 Go-built `.so`s load in same process. ~2–6 MB minimum per plugin. (Agent F)
- **TypeScript "plugin" tier** (`carbon-ideas/_extracted/ts-and-go/my-plugin-ts/`). Category error — runtime IS the JS engine. "TS plugins" are just npm code in user's bundle. (Agent F)
- **Inter-plugin RPC for v1** (`carbon-ideas/SDK/docs/08-inter-plugin-rpc.md`). 4 reference plugins don't call each other. Premature. (Agent F)
- **Plugin marketplace SaaS in v1** (`carbon-ideas/production/runtime-v1/04-plugin-distribution.md` registry). 2-year project. Static-file registry index in v1.5; SaaS only at v3+ if needed. (Agent F)
- **Plugin source-map debugging across the FFI** (`carbon-ideas/production/v2/03-plugin-model.md§3.5`). v2/v3 quality-of-life. (Agent F)
- **Plugin permission delegation** (`carbon-ideas/production/v2/03-plugin-model.md§3.3`). v2. (Agent F)
- **Custom devtools panels (`devtools.panel` cap)** (`carbon-ideas/SDK/docs/06-devtools-integration.md`). v2. (Agent F)

### Languages / DSLs / formats
- **OCaml for build tooling** (`carbon-ideas/suggestions/languages/functional-and-typed.md§OCaml`). Adding a third toolchain to a Rust+TS project is romance, not roadmap. (Agent E)
- **Lua / Rhai / Wren / Steel / Janet / Fennel / Gluon / Terra for plugin scripting** (`carbon-ideas/suggestions/languages/embeddable-scripting.md`). QuickJS is enough. A second runtime is pure tax. (Agent E)
- **WIT + Wasm Component Model in v1** (`carbon-ideas/suggestions/DSL/sandboxing-and-runtime.md`). Wasmtime is ~6 MB; would dwarf the kernel. v2 only if marketplace use case lands. (Agent E)
- **Cap'n Proto / FlatBuffers / Protobuf / Bond / Avro / ASN.1 / RIB / Bebop / CBOR for IPC** (`carbon-ideas/suggestions/DSL/schemas-and-ipc.md`). Codegen ceremony for in-process IPC. (Agent E)
- **CUE / Dhall / Nickel / KCL / Jsonnet / Starlark / HCL for config** (`carbon-ideas/suggestions/DSL/configuration.md`). Stay on TOML. (Agent E)
- **Pkl in v1**. Right answer at scale; revisit when there are 5+ third-party plugins with non-trivial config schemas. (Agent E)
- **Halide / Triton / Futhark / ISPC / OpenCL** (`carbon-ideas/suggestions/DSL/gpu-and-shaders.md`). No GPU/SIMD plugin in scope. (Agent E)
- **TLA+ / PlusCal / Quint / P / Alloy / ProB** (`carbon-ideas/suggestions/DSL/state-machines-and-modeling.md`). No distributed tier. (Agent E)
- **Move / Michelson / Aiken / Pact** (`carbon-ideas/suggestions/languages/smart-contract-inspirations.md`). Smart-contract languages — irrelevant. (Agent E)
- **Automerge / Yjs / Loro / Replicache / Electric SQL / libp2p / Hypercore / Differential Dataflow** (`carbon-ideas/suggestions/DSL/sync-and-crdt.md`). carbon-native is not a sync runtime. App authors install CRDTs as npm packages. (Agent E)
- **Noise Protocol / HACL\* / EverCrypt / Cryptol / Jasmin** (`carbon-ideas/suggestions/DSL/crypto-and-supply-chain.md`). v1 has no crypto surface. (Agent E)
- **CLI in Zig** (`carbon-ideas/production/runtime-v1/00-overview.md§Q2` + user's Zig question). Zig wins nothing measurable for a build tool. Stay on TS+Bun + Rust shim. (Agents D, G)
- **Full Rust CLI rewrite at v1.0**. Per agent D: 6–12 weeks for no measurable user-facing latency win; redirect to OPT-6 + CLI-2 for 100× larger user impact. (Agent D)

### Production scope creep
- **Mobile GA (iOS/Android)** (`carbon-ideas/production/long-roadmap/03-v3.md§v3.1, §v3.2`). Flutter and React Native each spent 5+ years on mobile. v3 only if multiple paying enterprises ask. (Agent G)
- **Distributed plugins (TCP+TLS, mDNS, capability projection across machines)** (`carbon-ideas/production/long-roadmap/03-v3.md§v3.3`). Rebuilding Erlang. Contradicts the "tiny native runtime" pitch. (Agent G)
- **Multi-engine compositor coexistence (Skia + UIKit hybrid surfaces)** (`carbon-ideas/production/long-roadmap/03-v3.md§v3.2`). Architectural kludge that lets you say "we support iOS" without actually supporting iOS. (Agent G)
- **Visual editor + bidirectional source sync + CRDT collaboration + Figma round-trip** (`carbon-ideas/production/long-roadmap/04-v4.md`). Reframe as "what third parties build on a stable Carbon DSL." Carbon-team scope is ~zero here. (Agent G)
- **AI codegen as first-party (`carbon-ideas/production/roadmap/08-ai-and-tooling.md` + `04-v4.md§v4.1`)**. The DSL being LLM-friendly is *strategic optionality*, not a product the framework team should sell. (Agent G)
- **Design-token round-trip with Figma / Sketch** (`carbon-ideas/production/long-roadmap/04-v4.md§v4.3`). Third-party scope. (Agent G)
- **Deterministic time + scheduler + session replay + audit replay** (`carbon-ideas/production/long-roadmap/04-v4.md§v4.4`; `carbon-ideas/production/v2/06-devtools-v2.md§6.3`). Cross-version-risks #6 itself flags determinism overhead. Benefit (compliance audit) is fictional. (Agent G)
- **v3 LTS commitment + governance dashboard + SBOM-shippable-to-SIEM** (`carbon-ideas/production/long-roadmap/03-v3.md§v3.4`). Don't promise LTS until a contract pays for it. SBOM-as-flag yes (cargo-cyclonedx is free), the rest if asked. (Agent G)
- **Web target with "performance parity within 2x of desktop"** (`carbon-ideas/production/long-roadmap/03-v3.md§v3.0`). CanvasKit struggles. Narrow scope acceptable; performance promise reckless. (Agent G)
- **Telemetry on by default; OpenTelemetry-shaped emission**. Off-by-default in v1; opt-in API in v1.0; never enable without consent. (Agents C, G)
- **Runtime "command not found" for denied capabilities**. Structured error referencing the missing `@needs` line — never silent or generic. Already implied by SEC-1; (G69). (Agent G)

### Things the docs proposed that we treat as guardrails (do-not-do), not features
- **Cross-process IPC by default for plugins** (`carbon-ideas/production/runtime-v1/06-polish-checklist.md§Plugin sandboxing (v1 floor)`). v1 is in-process. (Agent G, decision 2.5)
- **WiX 3 installer choice** (Tauri's). WiX 4/5 from day one. (G38)
- **`--deep` codesign on macOS** (Tauri default). Bottom-up only. (G40)
- **Single-cert-on-laptop signing** (industry default). Cloud HSM via `signCommand`. (G43)
- **Default Hardened Runtime entitlements include `cs.allow-jit` and `cs.allow-unsigned-executable-memory`** (Tauri default). Empty entitlements file unless justified line-by-line. (G42)
- **JSON-IPC at >1 kHz / binary** (Tauri pain point). Zero-copy binary IPC for typed arrays from v1. (G14, agent G)
- **WebView embedding** (Tauri default). Skia-first, end of discussion. (G12)
- **Auto-downloaded toolchains at build time** (Tauri pain point). `doctor` reports missing tools and prints install URLs. (G49)

---

## 8. Open questions still needing a call

These are decisions the triage didn't fully resolve. Each needs a human call before the relevant epic ships.

1. **AccessKit kernel or plugin?** AccessKit is ~150–300 KB; required by EN 301 549 / Section 508 for enterprise sales; impossible to retrofit. Either bake it into the kernel (cuts into the 1.5 MB budget by ~10%) or ship as `carbon-a11y` *required* plugin (every app declares it). Agent A flagged the inconsistency; the budget pressure says "plugin," the retrofit-impossibility says "kernel." Deferred call.
2. **Drop tokio entirely from `carbon-mini`?** OPT-8 investigates. If profile shows tokio is unused in mini's UI loop, removing saves ~300–700 KB. Worth doing IF profile confirms; not in any source doc. Awaiting Tracy data.
3. **`opt-level=z` vs `opt-level=s` after OPT-1 lands?** Once kernel is ≤1.6 MB, the `z`/`s`/`3` tradeoff shifts. Currently `z` is correct given the 4× overage; once that closes, benchmark all three on the now-bounded binary.
4. **Internal-modules-only vs public-API in v1?** `bad practises/01§4` says "mark plugin API `#[doc(hidden)]` until 6 months stable" — directly contradicts the current path which already has 4 public reference plugins. Decision needed: are these internal v1 or already public? Recommendation: treat the 4 first-party plugins as internal until ABI v1.0 is frozen (PLG-7); document that tier explicitly.
5. **Update channel granularity (stable / beta / nightly)?** DIST-1 ships channels but the *number* of channels is open. Recommend: `stable` + `beta` for v1.0; add `nightly` only when there's a real audience for it.
6. **First-party plugin set composition v1.0 — exact 10?** STDLIB-2 lists 10 (fs, http, dialog, clipboard, updater, tray, menu, notifications, shell, sqlite). Some of these are non-trivial (`http`: rustls + reqwest = 2+ MB; `sqlite`: rusqlite = 1 MB). Each is a small project. Decision needed: is `http` a single plugin or split (`http-client`, `https-server`, ...)?
7. **Does carbon-native ship a webview-island escape hatch ever?** `carbon-ideas/production/long-roadmap/03-v3.md§v3.2` proposes "hybrid surface tests" — a way to embed an OS webview in a carbon-mini window. Rejected by G12 for v1; revisit if a real customer needs an embedded Stripe checkout. Default answer: NO.
8. **Solid version pinning policy.** SDK and apps both depend on Solid; carbon's `solid-extensions` (FRAME-1) layers on top. When Solid 2.x ships, carbon needs a pinning policy. Recommend: pin Solid major; SDK ABI bumps only on Solid major bump.

---

## 9. Per-source-doc index

This index maps every read source doc to the section(s) of this roadmap it informed. So you can audit that nothing got dropped silently.

### `carbon-ideas/features/architecture/`
- `01-host-and-language.md` → Decision 2.2; section 1 LOAD-1 framing.
- `02-process-and-window-model.md` → Decision 2.5, 2.10; G2; epics PLG-1, PLG-6, OPT-1.
- `03-threading-and-concurrency.md` → FRAME-1, FRAME-2; G27.
- `04-memory-and-allocation.md` → OPT-2 (mimalloc); decision 2.12.
- `05-rendering-and-gpu.md` → DELETE-Skia-references / agent A note; OPT-3, OPT-4; TEXT-1.
- `06-reactivity-and-scheduling.md` → FRAME-1, FRAME-2.
- `07-layout.md` → STDLIB-1 (Layout), TEST-1.
- `08-js-engine-and-runtime.md` → Decision 2.4; epic CLI-1.
- `09-dsl-and-build-pipeline.md` → DSL-1; CLI-1, CLI-2; decision 2.3.
- `10-plugin-model.md` → PLG-1, PLG-6; LOAD-1 framing.
- `11-ipc-and-messaging.md` → Decision 2.15 (mostly killed); SEC-1 cap tokens.
- `12-permissions-and-security-arch.md` → SEC-1.
- `13-storage-and-persistence.md` → Decision 2.9 (storage→plugin).
- `14-networking.md` → Decision 2.9 (networking→plugin).
- `15-update-and-distribution.md` → DIST-1; decision 2.6.
- `16-devtools-and-observability.md` → DEV-1, DEV-2.
- `17-error-handling-and-failure-modes.md` → DIST-5; G16, G17, G36.
- `18-asset-pipeline.md` → CLI-5.
- `19-multi-platform-strategy.md` → DIST-3, DIST-4; G37.
- `20-testing-and-validation.md` → TEST-1, DEV-2.

### `carbon-ideas/features/performance/`
- `00-index.md` → table-of-contents only; flagged that filenames are wrong.
- `01-startup-and-binary.md` → OPT-1, OPT-5, OPT-7; decision 2.13; B2 contradiction with v2/01 noted.
- `02-memory.md` → OPT-2 (mimalloc); D2, D3, D7 in agent B's analysis.
- `03-cpu-microarchitecture.md` → OPT-5; G31; SIMD subset.
- `04-rendering-and-gpu.md` → OPT-3, OPT-4; ~70% killed as Skia-pilled (agent B).
- `05-js-engine-and-bytecode.md` → ✅ already done; agent B.
- `06-ipc-and-plugin-boundary.md` → PLG-6; decision 2.15.
- `07-reactivity-and-scheduling.md` → FRAME-1.
- `08-layout.md` → I1, I2, I3, I4, I5 in agent B; STDLIB-1.
- `09-storage-and-io.md` → OPT-7; J subset in agent B.
- `10-networking.md` → mostly to `carbon-net` plugin; K subset.
- `11-build-toolchain-and-dev-loop.md` → CLI-1, CLI-2, OPT-2; C subset.
- `12-stack-changes-considered.md` → mostly killed (V8/Vello/Zig swap); section 7.
- `99-micro-list.md` → mined for individual P3 items; mostly already covered above.

### `carbon-ideas/features/security/`
- `00-index.md` → table-of-contents only.
- `01-capability-model.md` → SEC-1.
- `02-sandbox-architecture.md` → PLG-6; decision 2.5; tier 3 killed.
- `03-memory-safety.md` → SEC-3.
- `04-supply-chain.md` → DIST-2.
- `05-js-engine-hardening.md` → ✅ partially done (bytecode-only); SES + resource limits are P1.
- `06-ipc-protocol-security.md` → decision 2.14; G19, G20.
- `07-plugin-abi-security.md` → SEC-2; PLG-1.
- `08-code-signing-and-boot.md` → DIST-1, SEC-2.
- `09-hardware-secrets.md` → mostly killed; SEC-4 keychain integration.
- `10-network-security.md` → DIST-1 (cert pinning for update); rest in `carbon-net` plugin.
- `11-storage-encryption.md` → killed (no user-data API yet).
- `12-update-mechanism.md` → DIST-1; full TUF killed for v1.
- `13-renderer-security.md` → mostly N/A (tiny-skia memory-safe); subset in TEXT-1.
- `14-worker-thread-isolation.md` → SEC-3.
- `15-side-channels.md` → mostly killed; constant-time crypto kept (SEC-4).
- `16-formal-verification.md` → killed for v1.
- `17-anti-tampering-attestation.md` → killed (theatre).
- `18-telemetry-privacy.md` → G56.
- `19-secrets-handling.md` → SEC-4.
- `20-defense-in-depth.md` → composes from SEC-1 through SEC-3.
- `21-threat-models.md` → SEC-5.
- `99-200-smaller-items.md` → mined for individual items; most folded into above epics.

### `carbon-ideas/findings/`
- `01-runtime-optimization.md` → OPT-2, OPT-5, decision 2.12; ✅ many items done.
- `02-skia-frontend-unified-architecture.md` → killed as Skia-pilled; subset in TEXT-1, A11Y-1, STDLIB-1.
- `03-domless-react-native-bindings.md` → KILLED (decision 2.23, agent A).

### `carbon-ideas/framework/docs/`
- `00-12` → FRAME-1 (cherry-pick 5 wins as Solid extensions; do not replace Solid). Decision 2.7.

### `carbon-ideas/bad practises/`
- `00-index.md` → table-of-contents only.
- `01-architecture-bad-practices.md` → guardrails G1–G11.
- `02-ipc-bridge-bad-practices.md` → guardrails G14–G21.
- `03-webview-and-native-rendering.md` → guardrails G12, G13, G22, G23.
- `04-native-integration-bad-practices.md` → guardrails G22–G24.
- `05-rust-coding-bad-practices.md` → guardrails G25–G36.
- `06-build-distribution-bad-practices.md` → guardrails G37–G51.
- `07-security-bad-practices.md` → guardrails G52–G67.
- `08-improvements-over-tauri.md` → cross-cutting; informs decisions 2.6, 2.18; G68, G69.

### `carbon-ideas/SDK/`
- `ARCHITECTURE.md` → PLG-1.
- `README.md` → PLG-5 (SDK polish).
- `docs/01-plugin-abi.md` → PLG-1; decision 2.16.
- `docs/02-permission-model.md` → PLG-2, SEC-1; decision 2.17.
- `docs/03-ipc-protocol.md` → decision 2.15; PLG-1.
- `docs/04-lifecycle-and-hot-reload.md` → PLG-3.
- `docs/05-resource-handles.md` → PLG-8.
- `docs/06-devtools-integration.md` → PLG-9.
- `docs/07-versioning.md` → PLG-7.
- `docs/08-inter-plugin-rpc.md` → KILLED for v1; decision 2.24.
- `docs/09-threading-model.md` → PLG-1, FRAME-2.
- `docs/10-manifest-schema.md` → LOAD-4 (`plugin.toml`).

### `carbon-ideas/_extracted/` (cross-language plugin scaffolds)
- `my-plugin-scaffold/` (Rust) → PLG-5 tier 1; informs LOAD-2.
- `cpp-zig-csharp/my-plugin-cpp/` → tier-2 community via header.
- `cpp-zig-csharp/my-plugin-zig/` → tier-2 community; PLG-5 tier-1 if Zig is in toolchain (decision 2.21).
- `cpp-zig-csharp/my-plugin-csharp/` → KILLED (NativeAOT 5–15 MB minimum).
- `ts-and-go/my-plugin-go/` → KILLED (runtime conflicts on Linux).
- `ts-and-go/my-plugin-ts/` → KILLED (category error — runtime IS the JS engine).

### `carbon-ideas/DSL/`
- `README.md`, `docs/01-syntax.md` → DSL-1.
- `docs/02-compilation.md` → DSL-1 (kill preprocessor).
- `docs/03-type-generation.md` → CLI-3.
- `docs/04-permissions.md` → SEC-1, DSL-1 (`@needs` retained).
- `docs/05-diagnostics.md` → CLI-3 diagnostics engine.
- `docs/06-asset-pipeline.md` → CLI-5, DSL-1 (`asset()` retained).
- `docs/07-worker-boundary.md` → DSL-1 (`worker fn` becomes JSDoc; analysis retained).
- `docs/08-draw-blocks.md` → KILLED for v1 (decision 2.1).
- `docs/09-versioning.md` → simplified into PLG-7.
- `docs/10-framework-integration.md` → FRAME-1.
- `babel-plugin/src/*` → existing implementation; CLI-1, DSL-1 reuse.

### `carbon-ideas/suggestions/DSL/`
- `top-picks-by-concern.md` → cross-cutting reference for agent E.
- `configuration.md` → decision 2.22 (TOML); Pkl deferred.
- `crypto-and-supply-chain.md` → KILLED for v1 (no crypto surface).
- `docs-and-content.md` → DOC-1 docs site.
- `gpu-and-shaders.md` → KILLED for v1; WGSL niche if/when canvas plugin demands.
- `observability-and-telemetry.md` → `tracing` only; OTel deferred.
- `parsing-and-formats.md` → KILLED for v1.
- `policy-and-permissions.md` → SEC-1 (Cedar/Biscuit etc. KILLED).
- `sandboxing-and-runtime.md` → WIT/Wasm KILLED for v1.
- `schemas-and-ipc.md` → decision 2.22 (MessagePack on worker IPC only).
- `state-machines-and-modeling.md` → KILLED for v1.
- `sync-and-crdt.md` → KILLED (not a sync runtime).
- `ui-and-styling.md` → STDLIB-1, FRAME-1.
- `verification-and-analysis.md` → mostly KILLED; `proptest` + cargo-fuzz kept.
- `README.md` → cross-cutting only.

### `carbon-ideas/suggestions/languages/`
- `top-picks-by-role.md` → cross-cutting reference.
- `concurrent-and-network.md` → Go KILLED.
- `embeddable-scripting.md` → KILLED (decision 2.4 stays QuickJS).
- `functional-and-typed.md` → OCaml KILLED.
- `numerical-and-array.md` → KILLED for v1.
- `smart-contract-inspirations.md` → KILLED.
- `systems-cores.md` → Rust kept; Zig as `zig cc` only (decision 2.21); Odin/Jai/etc KILLED.
- `verified-and-safe.md` → KILLED for v1.
- `README.md` → cross-cutting.

### `carbon-ideas/suggestions/_research/`
- `networking.md` → `carbon-net` plugin scope.
- `performance.md` → reference for OPT-2, OPT-5.
- `quality.md` → DEV-2, DIST-2.
- `security.md` → SEC-1 through SEC-5.

### `carbon-ideas/production/`
- `babel-and-modules/00-09` → CLI-1, CLI-2; decision 2.3, 2.4; cross-cutting agent D analysis.
- `ecosystem/00-09` → DEV-1, DEV-2, CLI-3, DOC-1, STDLIB-2.
- `long-roadmap/00-06` → mostly killed for v1; mined for v2 + v3 candidates.
- `roadmap/00-08` → mined for individual epics.
- `runtime-v1/00-06` → CLI-4, DIST-1, DIST-4, DIST-5, PLG-4.
- `tauri-reference/00-08` → guardrails (G37–G51, G68, G69); DIST-1, PLG-2.
- `v2/00-11` → v2 column of timeline; subset of agents F, G analysis.

---

## 10. Net summary

**carbon-native's distinctive value is four words: tiny native runtime + capability codegen + Solid + tiny-skia.**

Everything in this roadmap exists to ship those four words convincingly by v1.0. Everything not on this roadmap was rejected because it contradicted one of those four words, or because it was ROI-negative for the engineering budget available, or because the source docs themselves admitted it was wishful, or because two source docs contradicted each other and the wrong-frame-of-reference one (Skia/V8/multi-framework/in-process-RPC) lost.

The single most expensive things to get wrong, in order:

1. The plugin ABI shape (PLG-1 + PLG-7) — fix it once, before external authors arrive.
2. The capability model (SEC-1 + PLG-2) — Carbon's #1 differentiator vs Tauri/Electron; ~1 ns integer-indexed handle table, never per-call HMAC or string-keyed hashmap.
3. The IPC schema versioning (G14, decision 2.22) — break this and every plugin recompiles forever.
4. The renderer choice (decision 2.8) — saying NO to Skia/wgpu/Vello in the kernel saves multi-MB and unblocks deterministic CI rasterization for free.
5. The CLI / build pipeline shape (CLI-1, CLI-2, decision 2.2) — TS+Bun with growing Rust shim is the synthesis; Zig nowhere near the CLI; build cache ships first.

The single most expensive temptation to resist is **promising mobile, web, AI, visual editor, CRDT, replay, or distributed plugins anywhere in the v1 marketing**. Each of those is a multi-year company. Carbon's job is to ship a tiny, fast, capability-checked native desktop framework that beats Tauri on three measurable axes and Electron on every axis. That's the whole pitch. Anything else is the product of someone else's company.

— end —
