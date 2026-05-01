# UI and Styling DSLs

> The webview side of a Tauri-like framework is fundamentally a UI DSL problem: how do you let users describe a component tree once, get hot reload, and not pay for a virtual DOM you don't need? On the styling side, every project starts with hand-written CSS and ends with Tailwind because constraints beat creativity at scale. This file covers both axes.

## .slint
**What it is:** Declarative UI DSL for Rust/C++/JS desktop and embedded; native renderer.
**Superpower:** Designer-friendly DSL that VSCode/Figma plugins edit live; compiles to native; property bindings, state machines, animations all in one `.slint` file.
**Where it plugs in:** A direct competitor to a webview-based framework, but the *DSL design* — non-XML, non-JS, hot-reloadable — is the model to study and possibly offer as an alternative renderer.
**Maturity:** v1.x stable.
**Home:** https://slint.dev

## RSX (Dioxus)
**What it is:** JSX-shaped Rust macro DSL; targets web, desktop (webview), mobile, TUI.
**Superpower:** Type-checked at compile time; hot reload of RSX without recompiling Rust. Closest existing analog to a "Tauri-like Rust framework."
**Where it plugs in:** Direct reference design — steal hot-reload ergonomics, RSX shape, signal-based reactivity.
**Maturity:** v0.6+ active.
**Home:** https://dioxuslabs.com

## `view!` (Leptos)
**What it is:** Fine-grained reactive Rust framework with a `view!` macro.
**Superpower:** Signals (à la SolidJS) compile to surgical DOM updates — no virtual DOM diffing.
**Where it plugs in:** Renderer-side option for users who want maximum perf; the signal model is *the* state-management primitive worth copying.
**Maturity:** v0.7+ stable.
**Home:** https://leptos.dev

## Sycamore
**What it is:** Solid-style reactive Rust framework, simpler than Leptos.
**Superpower:** Minimal runtime, reactive scopes, ergonomic `view!` macro.
**Where it plugs in:** Lighter alternative to Leptos for embedded webviews.
**Maturity:** Stable but smaller community.
**Home:** https://sycamore.dev

## Xilem (Linebender)
**What it is:** Data-oriented Rust UI; modern reactive successor to Druid.
**Superpower:** View tree as plain Rust values + clever diffing — the cleanest reactive Rust UI proposal yet.
**Where it plugs in:** Architectural inspiration: "view trees are values, diffed cheaply" is gold for hot-reload stories.
**Maturity:** Active development.
**Home:** https://github.com/linebender/xilem

## Iced
**What it is:** Pure Rust Elm-architecture GUI.
**Superpower:** Strict TEA discipline — `Message` → `update` → `view` — gives unmatched testability for IPC-heavy state.
**Where it plugs in:** Reference for a Rust-first UI option; Elm's architecture is the cleanest pattern when state mutates from many sources.
**Maturity:** Pre-1.0 but in production (System76 Cosmic DE).
**Home:** https://iced.rs

## QML (Qt)
**What it is:** Mature declarative UI markup with property bindings + JS for behavior.
**Superpower:** 15+ years of designer-friendly markup; bindings reactive by default.
**Where it plugs in:** Reference for "what does a *mature* declarative UI DSL look like after decades of feedback."
**Maturity:** Very mature.
**Home:** https://doc.qt.io/qt-6/qmlapplications.html

## Makepad Live DSL
**What it is:** Live-editable UI DSL for Rust, GPU-rendered, designer + code modes unified.
**Superpower:** Live-edit values from a running app — change a color, watch it propagate without restart.
**Where it plugs in:** Steal the live-DSL idea for theme/styles in a webview app — bypass full reload for design tweaks.
**Maturity:** Pre-1.0; flashy demos.
**Home:** https://makepad.nl

## SwiftUI-style result builders
**What it is:** Declarative views via Swift result-builder DSL; binding via property wrappers.
**Superpower:** `@State`, `@Binding`, `@Observable` — zero-ceremony state plumbing; result builders compose without runtime overhead.
**Where it plugs in:** Inspiration for a Rust macro DSL with attribute-driven state; pair with reactive primitives.
**Maturity:** Mature (Apple).
**Home:** https://developer.apple.com/xcode/swiftui

## Tailwind CSS
**What it is:** Utility-first CSS; atomic classes with build-time purge.
**Superpower:** Tiny bundles after JIT purge; default constraints (spacing, color) prevent design drift; v4's Oxide engine is Rust-native.
**Where it plugs in:** Default styling for the webview side; ship a preset config.
**Maturity:** Industry-standard.
**Home:** https://tailwindcss.com

## UnoCSS
**What it is:** Atomic CSS engine, customizable rules, fast.
**Superpower:** Author your own utility presets — DSL for inventing utilities. Often faster than Tailwind v3 (v4 closes the gap).
**Where it plugs in:** Better engine if you want to ship the framework's own design-system utilities.
**Maturity:** Stable.
**Home:** https://unocss.dev

## vanilla-extract
**What it is:** TS-typed CSS-in-JS that compiles to static `.css` at build.
**Superpower:** Zero runtime — all styles resolved at build; TS types for tokens, recipes, variants.
**Where it plugs in:** Best-in-class for typed styling in a webview without runtime tax.
**Maturity:** Stable.
**Home:** https://vanilla-extract.style

## Stitches (paused)
**What it is:** CSS-in-JS with variants + tokens, near-zero runtime.
**Superpower:** First-class `variants` + `compoundVariants` — design-system primitives baked in.
**Where it plugs in:** Project paused but its API is the reference design for variant systems.
**Maturity:** Spec stable, project paused.
**Home:** https://stitches.dev

## Lightning CSS
**What it is:** Rust-based CSS transformer (Parcel team).
**Superpower:** Fast, browser-targeted polyfilling, plays nicely with a Rust-native build chain.
**Where it plugs in:** Bundler/transform layer for any framework that ships its own CSS pipeline.
**Maturity:** Stable.
**Home:** https://lightningcss.dev

## Recommendation for this framework

**Pick a renderer story first, then layer DSLs on top.** A Tauri-like framework has two honest options: webview-only (use what the webview gives you, integrate Dioxus/Leptos for users who want Rust-side rendering) or webview-plus-native (offer Slint/Iced as opt-in alternative renderers). Don't try to invent a third UI DSL from scratch — none of the existing ones is so bad that the maintenance burden of a homegrown one is justified.

**For the webview side, RSX (Dioxus) is the closest reference design** because Dioxus is *already* a Tauri-like framework written in Rust. Steal the RSX shape, the hot-reload-without-recompile mechanism, and the signals-based reactivity. **Leptos `view!`** is the alternative if your users care about fine-grained reactivity over JSX familiarity. Both are better than rolling your own macro.

**For the styling side, Tailwind is the default — full stop.** v4 Oxide is Rust-native, the constraint discipline pays for itself in any team larger than two people, and shipping a preset config is a one-time cost. Add **vanilla-extract** as the typed escape hatch when components need design-system tokens with TS guarantees. Skip Stitches (paused), use UnoCSS only if you have a specific need to ship custom utility presets, and ship **Lightning CSS** as the underlying transformer because it composes with the rest of a Rust toolchain.

**Steal one big idea from Makepad: live DSL editing for theme values.** Editing a color and watching it propagate without a full reload is the kind of UX that defines a framework's design-tool story. You don't need Makepad's whole stack to do this — exposing a `theme.toml` (or `theme.pkl`) that hot-reloads on change gets 80% of the value.

Slint, QML, Xilem, Iced, and SwiftUI-style builders are best treated as *idea sources*. Slint's hot-reload-aware DSL design, QML's twenty-year accumulation of declarative-binding lessons, Xilem's "view trees are values," Iced's TEA strictness, and SwiftUI's result-builder ergonomics all reward a careful read even if you don't adopt them.
