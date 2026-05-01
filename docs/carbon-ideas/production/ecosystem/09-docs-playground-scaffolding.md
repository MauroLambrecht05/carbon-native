# Docs, Playground, Scaffolding (and a note on mobile/web)

## Why this is Tier 0

People decide whether to adopt Carbon in the first ten minutes. Those ten minutes are: read the docs, run `carbon create`, see something on screen. If any of those is broken or boring, the prospect leaves. Solid's adoption inflected when the playground landed; Astro's adoption inflected when `npm create astro` got good. Carbon's adoption will inflect on the same axes.

## Pillar location

```
tooling/
├─ cli/             # `carbon` — the CLI. dev, build, create, types, audit, ...
├─ create/          # `carbon create` — templates + interactive prompts
└─ templates/       # the templates themselves (one per starter)

docs-site/          # the public website + docs + playground + REPL
├─ content/         # MDX/Markdown
├─ playground/      # in-browser DSL → Char → Skia (via CanvasKit-WASM)
└─ examples/        # browsable, runnable
```

## `carbon create`

Interactive, but fast. Three templates initially:

1. **`minimal`** — empty Char app, one window, one button. The quickstart.
2. **`with-plugin`** — same plus a Rust plugin scaffold demonstrating `native fn`.
3. **`devtool-app`** — a serious starter: state mgmt, multi-window, SQLite, theming, a11y, tests. The "this is what real Carbon looks like" template.

Templates are versioned with the framework; `carbon create --version 1.2.0` pins. They live in their own repo so the docs site can link directly to them.

## Docs site

**Recommendation: build the docs site itself in Carbon-on-the-web** (see "Mobile/web targets" below) — eventually. For v1, build it on Astro + MDX, because the docs site has to ship before the web target is ready.

Structure:

- **Tutorial.** 10-page guided walkthrough that ends with a working multi-window app. SolidStart-style.
- **Concepts.** Reactivity, scene graph, plugin model, capabilities. Short and theory-first.
- **Reference.** Auto-generated from typedoc + plugin manifest schemas.
- **Recipes.** Real problems: virtualized table, drag-drop file import, system tray, deep linking.
- **Compared to.** Tauri / Electron / Flutter — what's the same, what's different, when each is right. Honest about Carbon's weaknesses.

The "compared to" section is critical. Frameworks that pretend to have no weaknesses get distrusted; frameworks that name their tradeoffs get respected.

## Playground / REPL

**Recommendation: ship a real, in-browser playground that runs Char on Skia-WASM.** Yes, this is hard. Yes, it's worth it.

Skia compiles to WASM (Skia/CanvasKit). Char's reactivity is platform-agnostic Rust + TS. The DSL compiles in-browser via Babel-standalone. The plugin layer doesn't work in the playground (no native code) — but that's *fine*. The playground is for showcasing the framework + DSL + reactivity + drawing, not the plugin system. Plugins get a separate "plugin sandbox" in the docs that runs them in a server-side ephemeral container.

```
[Editor (Monaco)]  →  [Babel DSL pass]  →  [Char + Skia-WASM]  →  [<canvas>]
```

This doubles as smoke-test infrastructure for releases and as a free Carbon-on-web prototype.

## Scene-graph live editor

Inside the playground, link the editor to the running scene. Edit a `draw {}` block, see it live. Click on the canvas, jump to source. This is the same protocol the devtools (doc 01) speak, terminating in the browser instead of a separate inspector app. One protocol, two front-ends.

## Migration tools

Two migrations are foreseeable:

1. **`carbon migrate dsl <version>`** — bumps DSL syntax across versions.
2. **`carbon migrate from-tauri`** — best-effort port of a Tauri project's `tauri.conf.json` + `invoke` calls into Carbon's structure. Ambitious; signals seriousness; gets press.

## v1 vs later

**v1:** CLI with `dev`, `build`, `create`, `types`, `audit`; minimal + with-plugin templates; Astro docs site with tutorial + reference; simple in-browser playground (no plugins).
**Later:** devtool-app template, scene-graph live editor, plugin sandbox, migration tools, Carbon-on-web docs rewrite, REPL-as-IDE plugin for VS Code.

## Mobile / web targets — should there be?

**Web: yes, eventually, narrow scope.** Skia-WASM works. The reactivity layer is portable. The plugin layer is the obvious blocker. Carbon-on-web should be scoped explicitly to **render-only**: same DSL, same components, no native plugins, no filesystem, no windows. Useful for embedding Carbon UIs in marketing sites, in the playground, and as a docs delivery mechanism. Don't promise feature parity.

**Mobile: not yet, possibly never.** Mobile is a different beast: app store policies, OS-level lifecycle (background/foreground/killed), touch-first interaction patterns, completely different navigation idioms. React Native and Flutter spent years on each. Carbon's core thesis ("native desktop apps with web ergonomics") is desktop-shaped. A half-hearted mobile target dilutes the message. Better to *not* compete here than to compete badly. If mobile happens, it's a v3 conversation, with explicit funding.

## Risks & dependencies

- Docs rot. Pin a docs reviewer per release; CI fails on broken links and stale code samples (run them).
- Playground performance. Skia-WASM cold start is ~5MB+; aggressively cache and lazy-load.
- Template drift. Templates must build green on every release; CI gates this.
- Depends on: language tooling for typedoc generation (03), devtools protocol for live editor (01), security pillar's signing for template integrity (08).
