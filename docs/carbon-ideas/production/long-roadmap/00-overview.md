# Carbon Long-Range Roadmap — Overview (v1 → v4)

This dossier projects the Carbon project across four major versions. It does **not** restate
content from `production/runtime-v1/`, `production/ecosystem/`, `production/roadmap/`, or
`production/v2/` — those documents define the *substance*. This document defines the *arc*:
which capabilities crystallize at which version, which features unblock which, and what
"done" means for each major release.

Carbon is, at the floor, a Rust + Skia desktop framework with a Babel-transformed TSX DSL,
a Solid-replacement reactive runtime called **Char**, and a Rust + Zig plugin SDK. Tauri is
the comparison floor; everything beyond v1 is where Carbon earns the right to exist.

---

## The Four Theses

### v1 — "Tauri-equivalent floor"
Carbon becomes a framework you can ship a real desktop app with: project scaffold, dev
loop, production build, code signing, auto-update, plugin distribution, and a stdlib
that covers 80% of typical app surface. v1.x hardens this surface — diagnostics, more
bundler formats, plugin SDK polish, performance baseline guards. Nothing in v1 is
*novel*; everything in v1 has to *work*.

### v2 — "Carbon's distinctive value"
The promises v1 set up but did not realize. AOT JavaScript via Char's static reactivity
graph; IPC batching tuned for Skia frame budgets; layout-aware reactivity that lets the
framework skip work the renderer will throw away anyway; sandbox v2 with capability
forwarding; devtools time-travel; a Char-only path that drops the Solid compatibility
shim entirely; WASM plugins as a first-class peer to native plugins. v2.x extends with
a stdlib v2 redesign and a research-grade mobile prototype.

### v3 — "Platforms and scale"
Carbon stops being a desktop framework and becomes a render-anywhere framework. Web
target (render-only, no DOM diff), iOS GA, Android prototype, multi-engine coexistence
(Skia + native compositor on platforms that prefer it), distributed plugins (workers
addressable across machines), enterprise deployment (MDM, SSO/OIDC for plugin
registries, SBOM, supply-chain attestations). v3.x is enterprise hardening.

### v4 — "Authoring & AI"
The DSL is small, structured, and statically analyzable — which makes it a near-ideal
LLM target and a near-ideal visual-editor target. v4 introduces a visual editor with
bidirectional source sync, AI codegen integration, live collaboration on Carbon
designs, design-token round-trip with Figma/Sketch, and a simulation/replay
infrastructure that records a session and replays it deterministically. v4.x productizes
the authoring story.

---

## Pillar-Progression Matrix

Rows are pillars. Columns are end-of-major-version state. Each cell is the *state* at the
end of that major (i.e. v1's column reflects what v1.x has shipped by the time v2 begins).

| Pillar      | end of v1                                          | end of v2                                                              | end of v3                                                                       | end of v4                                                                |
| ----------- | -------------------------------------------------- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| CLI         | scaffold/dev/build/sign/publish/update             | + workspace mode, profile-guided builds, plugin lockfiles              | + remote build, MDM-aware install bundles, registry SSO                         | + visual-editor launch, AI-pair mode, replay packaging                   |
| Runtime     | Skia + winit window/event loop, IPC v1, updater    | AOT JS, IPC batching, sandbox v2, multi-window first-class             | Web-renderer target, iOS GA, Android prototype, native compositor coexistence   | Replay/simulation hooks, deterministic time, multi-user session runtime  |
| Framework   | Char with Solid-compat shim, suspense, error bnd   | Char-only, layout-aware reactivity, async transitions, server fns      | Universal Char (web/mobile parity), partial hydration on web                    | Char with collab CRDT primitives, AI-generated component scaffolds       |
| DSL         | Babel TSX with carbon JSX pragma, source maps      | Macro system, type-driven props, AOT-ready lowering                    | Cross-platform component variants, target-conditional compilation               | DSL <-> visual editor round-trip, LLM-friendly canonicalization          |
| SDK         | Rust + Zig plugin SDK, capability manifests        | WASM plugin tier, ABI v1 stable, plugin lockfiles                      | Distributed plugins, signed registries, supply-chain attestations               | Plugins authored visually, hot-swap during AI iteration                  |
| Devtools    | inspector, network panel, source map debugging     | time-travel, reactivity graph viewer, perf flamegraphs                 | remote debugging, prod traces, FlightRecorder export                            | live multi-cursor inspector, AI explain-this-state                       |
| Stdlib      | layout, forms, navigation, lists, theming v1       | stdlib v2 with composable primitives + headless variants               | platform-specialized variants (mobile gestures, web focus rings)                | design-token-driven, generated from tokens, Figma round-trip             |
| Security    | code signing, capability manifest, CSP             | sandbox v2, capability forwarding, per-plugin permission UX            | SBOM, SLSA L3 attestations, OIDC for registries, MDM policies                   | Audit-replay (every state change reproducible from log)                  |
| Mobile      | (none — design only)                               | research-grade prototype on iOS                                        | iOS GA, Android prototype                                                       | iOS+Android first-class for visual-editor consumption                    |
| Web         | (none)                                             | (research only)                                                        | render-only target (no DOM diff), Char on canvas/webgl                          | collaborative web preview of designs                                     |
| AI          | (none)                                             | (none — DSL stabilization is the prerequisite)                         | DSL-aware codegen via external tools                                            | first-class AI authoring, in-editor pair, prompt-to-component            |
| Enterprise  | basic licensing, code signing                      | private registry, plugin lockfiles                                     | MDM, SSO/OIDC, SBOM, audit log, attestations                                    | deterministic replay for compliance, governance dashboards               |

---

## Cross-Version Dependency Graph

Arrows read "blocks" — the source feature must ship before the target makes sense.

```
v1 stable IPC ─────────────► v2 IPC batching ─────────► v3 distributed plugins
       │                              │
       ▼                              ▼
v1 capability manifest ─► v2 sandbox v2 ─► v3 SBOM/attestations ─► v4 audit-replay

v1 Babel DSL ──► v2 macro system ──► v2 AOT JS ──► v4 visual editor round-trip
       │                                                  ▲
       └──► v2 type-driven props ─────────────────────────┘

v1 Char with Solid-compat ──► v2 Char-only ──► v2 layout-aware reactivity
                                       │                     │
                                       ▼                     ▼
                               v3 universal Char ────► v4 collab CRDT primitives

v1 plugin SDK (Rust+Zig) ──► v2 WASM plugin tier ──► v3 signed registries
                                       │
                                       ▼
                               v3 distributed plugins ──► v4 visual plugin authoring

v1 updater ──► v1.x delta updates ──► v3 MDM-aware install bundles

v2 devtools time-travel ──► v3 FlightRecorder ──► v4 simulation/replay infra
```

Three of these chains are *load-bearing*:

1. **IPC chain.** v1 must lock IPC framing before v2 batches it. v2 batching defines
   the wire format that v3 distributed plugins extend across machines. Breaking v1's
   IPC framing in v2 is the single most expensive mistake possible.
2. **DSL chain.** The DSL has to stabilize in v1, gain macros in v2, then stay shape-
   compatible through v4 so the visual editor can round-trip. A v3 DSL break costs
   v4 a year.
3. **Capability chain.** Capability manifests in v1 are the substrate sandbox v2 in v2
   refines and SBOM/attestations in v3 sign. v4's audit-replay is just this same
   chain serialized to disk.

---

## How to Read the Rest of This Roadmap

- `01-v1.md` — v1 + v1.x in detail.
- `02-v2.md` — v2 + v2.x.
- `03-v3.md` — v3 + v3.x.
- `04-v4.md` — v4 + v4.x.
- `05-feature-to-version.md` — every feature mentioned across all dossiers, mapped to
  the version that delivers it.
- `06-cross-version-risks.md` — risks that span versions: ABI stability, ecosystem
  fragmentation, mobile divergence, AI dependence.
