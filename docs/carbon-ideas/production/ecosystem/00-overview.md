# Carbon Ecosystem Overview

Carbon today has three pillars: a **DSL** (Babel TSX overlay), a **framework** ("Char", a Solid-replacement reactive layer that writes straight into a Skia scene graph), and a **plugin SDK** (Rust + Zig). That's enough to *demo* an app. It is nowhere near enough to ship one. Tauri, Flutter, Electron, Expo, Solid and Bun all became credible only after they grew the boring infrastructure that surrounds the runtime.

## Executive summary

Three claims drive the rest of this document:

1. **A custom renderer makes accessibility, devtools, and stdlib widgets non-optional**, in a way they aren't for Tauri (which inherits the OS webview's AX tree, DevTools, and HTML stdlib for free). Carbon owns the pixels, so Carbon owns the AX tree, the inspector protocol, and the button. This is the single biggest cost driver in the ecosystem.
2. **The DSL's compile-time guarantees only land if the language tooling ships with them.** `@needs("fs:read")` failing at runtime defeats the point; it has to fail in the editor. That means a tsserver plugin and an LSP, not just a Babel plugin.
3. **Plugin trust is the security model.** `native fn` and `@needs` make the FFI surface explicit, but only signed plugins + capability tokens make it *safe*. This needs to land in v1, not v2 — retrofitting trust is how npm got into its current state.

## Prioritized pillar list

Tier 0 = required to ship; Tier 1 = required within ~6 months of ship; Tier 2 = grows organically.

| # | Pillar | Tier | Doc |
|---|---|---|---|
| 1 | Devtools & inspector (reactivity, scene-graph, IPC, frame profiler) | 0 | 01 |
| 2 | Testing infra (component, golden-image, plugin mocks, runner) | 0 | 02 |
| 3 | Language tooling (type-gen, tsserver plugin, LSP, diagnostics) | 0 | 03 |
| 4 | Asset pipeline (images, fonts, SVG, shaders, bundler) | 0 | 04 |
| 5 | Stdlib of components + animation/gesture system | 0 | 05 |
| 6 | A11y / i18n / theming | 0 | 06 |
| 7 | State / routing / data / network | 1 | 07 |
| 8 | Security & sandboxing (plugin signing, caps, lockfile) | 0 | 08 |
| 9 | Docs site, playground, scaffolding (`carbon create`) | 0 | 09 |
| — | Telemetry / observability hooks | 1 | 07 |
| — | Mobile/web targets | 2 | 09 |

The 0/1 line is drawn at: *can a developer reasonably build, ship, and maintain a real app without it?* Routing and SQLite can ship as plugins post-launch; an inspector cannot, because by the time you need one you are already debugging blind.

## Dependency graph

```
                                  ┌──────────────┐
                                  │     DSL      │
                                  │ (Babel pass) │
                                  └──────┬───────┘
                                         │ lowering
                                         ▼
   ┌───────────────┐              ┌──────────────┐              ┌──────────┐
   │ Plugin SDK    │◄─── FFI ────►│  Framework   │◄────────────►│  Engine  │
   │ (Rust/Zig)    │              │   (Char)     │  scene graph │ (Skia +  │
   └──────┬────────┘              └──────┬───────┘              │  Rust)   │
          │                              │                       └────┬─────┘
          │ plugin.toml                  │ component tree              │
          ▼                              ▼                              ▼
   ┌───────────────┐              ┌──────────────┐              ┌──────────────┐
   │  Type-gen     │──── .d.ts ──►│ tsserver/LSP │              │   Devtools   │
   │  (03)         │              │   (03)       │◄─ protocol ──│    (01)      │
   └───────────────┘              └──────┬───────┘              └──────────────┘
                                         │
                       ┌─────────────────┼─────────────────┐
                       ▼                 ▼                 ▼
                ┌────────────┐    ┌────────────┐    ┌────────────┐
                │ Stdlib (05)│    │ A11y/i18n  │    │ State/     │
                │  + Anim    │    │ /theme (06)│    │ Router (07)│
                └─────┬──────┘    └─────┬──────┘    └─────┬──────┘
                      │                 │                 │
                      └────────┬────────┴────────┬────────┘
                               ▼                 ▼
                        ┌────────────┐    ┌────────────┐
                        │  Asset     │    │  Testing   │
                        │  pipeline  │    │   (02)     │
                        │   (04)     │    └─────┬──────┘
                        └─────┬──────┘          │
                              ▼                 ▼
                        ┌─────────────────────────────┐
                        │ Security / sandbox /        │
                        │ signing (08)                │
                        └──────────────┬──────────────┘
                                       ▼
                        ┌─────────────────────────────┐
                        │ Scaffolding / docs /        │
                        │ playground (09)             │
                        └─────────────────────────────┘
```

Read it as: arrows are "consumes" or "talks to". The framework and SDK are the structural keystones; everything else hangs off them via the DSL. Devtools and language tooling speak protocols *back* to the framework, so their schemas matter as much as their UIs.

## Summary of key opinions across all nine documents

1. **One canonical answer per concern.** Don't ship five state libraries. Don't ship four router conventions.
2. **Reuse: AccessKit, Sigstore, ICU4X, Vitest, sqlx, Skia.** These are the heavy components. Don't rebuild them.
3. **Protocols, not products.** Devtools, language tooling, testing, hot-reload, playground all reuse the same agent protocol. One wire format, many UIs.
4. **Trust shipped on day one.** Capability tokens enforced at runtime, signed plugins, lockfile. Retrofitting is how supply-chain disasters happen.
5. **Dogfood relentlessly.** Build the inspector in Carbon, the docs site in Carbon-on-web, the example app as the third starter template. If Carbon hurts to use, the team feels it first.
