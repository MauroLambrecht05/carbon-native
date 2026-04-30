# Carbon Roadmap — Overview

This dossier maps the path from spec/scaffold to a production-grade Carbon
runtime. The pieces — DSL, Char framework, Rust engine, Skia renderer,
plugin SDK — are individually plausible; the risk is in their seams. This
overview names the themes, ranks them, and shows where each piece blocks
the others.

## Themes

1. **Scheduling and reactivity.** A custom framework lives or dies by its
   scheduler. Carbon's case is harder than Solid's because plugin signals
   cross threads and FFI, and layout (Taffy) is a first-class dependency.
2. **Rendering pipeline.** `draw {}` lowering to Skia op lists is the most
   distinctive surface; we need to be sure it composes, caches, hit-tests
   and stays competitive with Compose/SwiftUI's imperative canvases.
3. **Threading model.** `worker fn` is in the DSL but the semantics of
   shared state, signal visibility, and cancellation are not pinned down.
4. **Capabilities.** `@needs` is the differentiator vs Electron/Tauri 1.x;
   Tauri v2 has set the bar with capability-scoped permissions.
5. **Hot reload and ABI.** Rust ABI instability is a known landmine; Zig
   plugin support compounds it. The compatibility promise must be stated.
6. **Process and window model.** One engine per window vs shared engine is
   a foundational choice — affects everything from memory to IPC.
7. **Mobile / WASM targets.** Realistic only after the desktop story is
   firm, but framework decisions made now lock those doors or leave them
   open.
8. **AI and tooling.** The DSL's small structured surface is unusually
   tractable for codegen and round-trip with design tools — an underrated
   strategic asset.

## Prioritization matrix (impact x effort)

```
                                  Impact
                low                medium                  high
        +----------------+--------------------+-------------------------+
   low  |                | (8) AI tooling MVP | (1a) Scheduler skeleton |
        |                |                    | (4) @needs static pass  |
        +----------------+--------------------+-------------------------+
Effort  | (7a) WASM POC  | (5a) JS hot reload | (1b) Layout-aware reactv|
medium  |                | (6) Window model   | (2a) draw -> op list    |
        |                |                    | (3) worker fn semantics |
        +----------------+--------------------+-------------------------+
        | (7b) iOS port  | (5b) Plugin reload | (2b) Compile-time scene |
   high |                | (5c) ABI policy    |     graph optimizer     |
        |                |                    | (7c) Mobile target      |
        +----------------+--------------------+-------------------------+
```

Read top-right first. Bottom-right is where the project is won or lost.

## Suggested ordering

Quarter 1 — pin the seams.
- Scheduler skeleton with frame batching (1a).
- `@needs` static collection + manifest merge (4).
- Window/process model decision (6).
- ABI compatibility policy written down (5c, doc only).

Quarter 2 — make the renderer real.
- `draw` -> Skia op-list lowering (2a).
- Layout-aware reactivity, Taffy bridge (1b).
- `worker fn` semantics frozen and implemented (3).

Quarter 3 — close the developer loop.
- JS hot reload with state preservation (5a).
- Plugin reload, capability re-check (5b).
- AI tooling MVP: `native fn` codegen from `plugin.toml` (8).

Quarter 4 — optimize and extend.
- Compile-time scene-graph optimizer (2b).
- Capability tokens + delegation (4 cont.).
- WASM POC, mobile feasibility study (7).

## Dependency graph (ASCII)

```
        [DSL Babel pass]
              |
              v
   +---- [ @needs collector ] -----> [capability runtime] --+
   |          |                                              |
   |          v                                              v
   |     [native fn codegen] <----- [plugin.toml types]  [tokens/delegation]
   |          |
   |          v
   |     [Char scheduler] <----- [layout (Taffy) deps] <-- [reactivity core]
   |          |                          ^
   |          v                          |
   |     [scene-graph commit] -----------+
   |          |
   |          v
   |     [draw -> Skia op list] ----> [scene-graph optimizer (compile time)]
   |          |
   |          v
   |     [renderer / Skia]
   |
   +-> [worker fn] -> [engine threads] -> [shared signal bus]
                                                |
                                                v
                                       [hot reload boundary]
                                                |
                              +-----------------+----------------+
                              v                                  v
                        [JS reload]                    [plugin reload (ABI)]
                                                                 |
                                                                 v
                                                       [WASM / mobile retarget]
```

The two structural keystones are the **scheduler** (everything reactive
flows through it) and the **capability runtime** (every FFI call is
gated by it). Get those wrong and the rest cannot recover.

## Open meta-questions

- Is Char a hard fork from Solid's design or a clean redesign? The README
  hedges; the answer affects API stability promises.
- Does Carbon ship a single binary engine or a cargo-installable
  workspace? Affects ABI story (5) and plugin distribution (4).
- Is the Babel plugin the long-term home, or a stepping stone to a
  swc/oxc-based pass? The DSL is small enough that swc is realistic.

Effort sizing legend used in the per-topic files: **S** = ~1 dev-week,
**M** = ~1 month, **L** = ~1 quarter, **multi-quarter** = >1 quarter.
