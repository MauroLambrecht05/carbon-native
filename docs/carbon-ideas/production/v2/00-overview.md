# Carbon v2 — Overview

> v1 made Carbon a credible Tauri replacement. v2 is the release where Carbon stops being defined by what it replaces and starts being defined by what only it can do.

## Elevator pitch

**v1:** "Tauri, but with Skia and a sane DSL."
**v2:** "The first desktop framework where the compiler knows your scene graph, the sandbox is derived from your source, and the same `.tsx` file ships to desktop, mobile prototype, and a CanvasKit web embed."

If v1 was about catching up to a 2024 floor, v2 is about exploiting the architectural choices v1 *made but did not cash in on*: Babel as a whole-program compiler, the engine owning both reactivity and layout, plugins as a typed capability surface, and Skia as a portable render target.

## Five themes

1. **The compiler earns its keep.** v1 used Babel to lower DSL constructs. v2 uses Babel to flatten scene graphs at build, batch IPC across statements, prove permission soundness, and emit AOT bytecode the engine reads on startup. Compile time is where v2 spends to make runtime cheap.
2. **The sandbox is derived, not declared.** Capabilities in v1 are a lockfile. In v2 they generate per-window OS sandbox profiles (sandbox-exec, AppContainer, seccomp+landlock), and the running plugin set is cryptographically attested at boot.
3. **Plugins become a tiered model.** Rust/Zig stays the high-trust path. WASM is the new zero-trust tier — install without reading the source. JS plugins handle the trivial case where Rust is overkill. Hot reload, source maps across FFI, and plugin-to-plugin permission delegation make plugins something users develop *during* a session rather than between sessions.
4. **Multi-window is first class.** Windows are not bigger components — they are processes the engine choreographs. Shared engine, worker windows, modal/side-panel/present primitives, cross-window state sync, persisted geometry. Carbon-as-shell becomes a viable architecture (think VS Code's window/extension-host split, but provided by the framework).
5. **Carbon goes where Tauri can't follow cheaply.** A research-grade iOS prototype (Skia is already there via Flutter), a render-only CanvasKit-WASM target for embeds and the docs playground, and an Android exploration. Mobile is *not GA* in v2 — but the v2 codebase is the one mobile lands in.

## Headline pitches by audience

- **App authors:** "Cold start drops to <120 ms. Plugins hot-reload. Your app's permissions become a real OS sandbox without you writing a profile. The same DSL embeds in a marketing page via WASM."
- **Plugin authors:** "Ship a WASM plugin and your users install it in one click without trusting you. Hot-reload works across a `cargo build`. Source maps step from TS into Rust into Zig."
- **Enterprises:** "Per-window capability scoping, attestation of running plugin set, OpenTelemetry out of the box, signed delta updates measured in kilobytes, remote SSH inspection for shipped builds."
- **OSS contributors:** "First-party stdlib (rich text, terminal, code editor, virtualised table) means new apps don't reinvent the same five primitives."

## What makes v2 different — the one-liner

v2 is the version where the things v1 *promised structurally* — layout-aware reactivity, capability-derived security, multi-target Skia — actually ship as user-visible features rather than as architectural footnotes.

## What is explicitly not v2

- Mobile GA. iOS is a prototype; Android trails.
- A Carbon-native package registry replacing npm/crates.io. The v1 registry continues; v2 adds a marketplace UI on top.
- A Carbon language. The DSL stays a Babel overlay. New constructs (item 2) are still labelled-statement / decorator / `using` shapes.
- A web target with plugins. Web is render-only — plugins are the line we don't cross.
- Replacing Skia. The renderer abstraction stays internal; Skia is the only backend.

## Themes mapped to files

| Theme | Files |
|---|---|
| Compiler earns its keep | `01-performance.md`, `02-dsl-evolution.md` |
| Sandbox is derived | `04-sandbox-and-security.md` |
| Plugins tiered | `03-plugin-model.md` |
| Multi-window first class | `05-multi-window-and-process.md` |
| Devtools v2 | `06-devtools-v2.md` |
| Stdlib | `07-stdlib-v2.md` |
| New targets | `08-mobile-prototype.md`, `09-web-target.md` |
| Standards | `10-standards-and-interop.md` |
| Ecosystem | `11-ecosystem-maturity.md` |

## Sequencing

v2 is **two-quarter scope minimum, four-quarter realistic**. Suggested phasing:

- **Q1**: Performance pass (compile-time scene flattening, IPC batching, AOT bytecode, startup target <120 ms). DSL evolution (stream operators, transactional `using`, finer effect scopes). Sandbox v2 desktop profiles.
- **Q2**: Plugin model evolution (WASM tier, hot reload, source maps). Multi-window primitives. Devtools v2 core (time-travel, scene-graph diff).
- **Q3**: Stdlib v2 primitives. Web target. Standards (OTel, AX tree, LSP, CDP).
- **Q4**: Mobile prototype. Marketplace UI. First-party plugin set polished. Signed delta updates productionised.

## Effort sizing legend (used throughout)

- **S** — one engineer, ≤2 weeks
- **M** — one engineer, 2–8 weeks; or two engineers ≤4 weeks
- **L** — one quarter, multi-engineer
- **multi-quarter** — spans v2 itself
