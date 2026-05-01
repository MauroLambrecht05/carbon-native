# 11 — Stdlib & first-party plugins

The stdlib is the box of components and plugins that ship with carbon-native, maintained by the carbon-native team, that an app author imports directly. It's the answer to the question: "OK, I made `carbon create my-app`. Where do buttons come from? Where does file system access come from? What does the framework actually give me, in the box, that I don't have to go shopping for on npm?"

Today, the answer is: not very much. The four reference plugins (`carbon-canvas`, `carbon-image`, `carbon-audio`, `carbon-extract`) exist as proofs that the plugin ABI works, but they aren't a stdlib — they don't cover the surface a real app needs, they don't have stable APIs we'd defend across versions, and they don't ship as `@carbon/*` packages a developer can `pnpm add`. The kernel boots a window. After that, you're on your own.

This epic is about closing that gap. v1.0 is when carbon-native stops being a runtime in search of a library and starts being a framework that ships the buttons.

## Why this is its own epic

Stdlib is downstream of almost everything else, but it's the thing the developer touches first. A developer who has just typed `carbon create` doesn't see the kernel size, doesn't see the plugin ABI, doesn't see the capability codegen. They see whether `<Button>` is importable, whether `<Input>` does what they expect, whether `Router` exists, whether they can show a save-file dialog without writing FFI by hand. The stdlib is the surface they grade us on.

It also has a unique architectural constraint that other epics don't: **every line of stdlib is a line that has to either ship in every app or be a separately downloadable plugin.** That ties stdlib decisions back to `00-the-frame/the-five-load-bearing-bets.md` Bet 1 (the size budget) in a way that's much more direct than, say, the renderer choice. If we ship a 400 KB animation library as part of the stdlib, every app pays 400 KB even if it never animates. If we ship it as a plugin, the app that needs it pays, and the app that doesn't, doesn't. Most stdlib calls — should this be a component, a plugin, both, neither — collapse into "are we OK with every app paying for this?"

The other reason it's its own epic is that the source material is full of stdlib proposals that range from "obviously yes" (a `<Button>` primitive) to "obviously no for v1" (rich text editor, code editor with LSP support, terminal emulator). Without a forcing document that says what's in v1 and what defers, the stdlib expands by accretion. An expanded stdlib is the same failure mode as an expanded kernel, just one layer up.

## The shape of "stdlib" in carbon-native

There are three distinct things people lump together as "the standard library." We're going to keep them separate because they have different lifecycles and different size implications.

**Components** are JSX-importable things that render. `<Button>`, `<Input>`, `<Stack>`, `<VirtualFor>`, `<Router>`. They are pure TypeScript + Solid + the JSX intrinsics the kernel exposes. They ship as part of the app's bundle, get bytecode-compiled with everything else, and add zero kernel size and a small per-app bundle cost (a few KB of JS per component, tree-shaken to whatever the app actually uses). The v1 component set is laid out in `v1-component-set.md`.

**First-party plugins** are native libraries (`.dll`/`.dylib`/`.so`) maintained by the carbon-native team that an app declares in `carbon.toml [plugins]` and gets via `carbon plugin add`. `@carbon/plugin-fs` for filesystem access, `@carbon/plugin-clipboard` for the OS clipboard, `@carbon/plugin-sqlite` for embedded database. Each is its own download — not in the kernel, not auto-included. The candidates for the v1 first-party set, with size and capability and maintenance-cost analysis, are in `first-party-plugins.md`. That file is a CHOICE; it lays out which 10 plugins are the right ones, but it does not pre-decide.

**Templates** are starter projects that `carbon create` scaffolds. Strictly speaking they aren't stdlib — they don't ship as code an app imports — but they're the developer's entrypoint to the stdlib, so they live here. The v1 templates are in `templates.md`.

The fourth thing — third-party plugins — also lives in this folder, because curating the third-party ecosystem is how stdlib quality gets defended over time. `third-party-curation.md` covers the index, badges, and the (deliberate) absence of a SaaS marketplace until v3 or later.

## What "every desktop app needs" looks like

Every desktop app, from a Markdown editor to a finance dashboard to a chat client, eventually needs roughly the same things. If we work backwards from "the developer should not have to install five third-party libraries to get a normal app working," the floor is approximately:

- **Layout primitives.** Stack, Grid, Split panes. A way to compose larger surfaces out of smaller ones without hand-writing flex math every time.
- **Form primitives.** Input, Select, Checkbox, Radio, Slider. The forms a CRUD app needs. Plus form-level state (validity, submission, errors).
- **Navigation.** A router. Some pattern for moving between top-level views. At minimum a single-window router; multi-window deferred to v1.1+ per `00-the-frame/`.
- **Lists.** Specifically a virtualised list. Without one, any app with more than a hundred items in a list is unusable. This is the make-or-break component per `carbon-ideas/production/ecosystem/05`.
- **Theming.** Tokens (colours, spacing, typography). Light/dark/system. Without this, every app re-invents its own design system on top of inline styles.
- **Filesystem access.** Read files, write files, watch directories. Practically every desktop app touches the disk.
- **Dialogs.** Open file, save file, message box, confirm. The OS-native pickers.
- **Clipboard.** Read and write text. Paste images.
- **HTTP.** Fetch some bytes from a server. WebSocket if you can swing it.
- **Notifications.** A toast through the OS notification centre.
- **System tray.** For background apps. Optional but expected.
- **Menu.** App menu (macOS) and context menus (everywhere).
- **Auto-update.** Without it, an app that ships once is an app that ships once.
- **Local storage.** Some persistence layer beyond the filesystem. SQLite is the right answer for ~90% of cases per `carbon-ideas/production/ecosystem/07`.

The components in the first half are stdlib (`v1-component-set.md`). The native capabilities in the second half are first-party plugins (`first-party-plugins.md`). The split between "ships as JSX code in every app" and "ships as a downloadable plugin per-app" is exactly the kernel-vs-plugin discipline applied one layer up.

## What we deliberately are NOT shipping in v1

There is a parallel list of things the source material wants us to ship, and which we are deliberately deferring or refusing:

- **A rich text editor.** `RichText` is in `production/v2/07-stdlib-v2.md` and explicitly is not v1. The reason: a correct rich text editor is six months of engineering (BiDi, IME, undo/redo with grouping, selection model, accessibility integration). Without it, apps that need rich text will reach for a webview, which is worse than using ours, which is worse than us not having one. The v2 commitment is real; the v1 absence is a choice. See `v1-component-set.md` for the explicit rationale.
- **A code editor / terminal emulator.** Same as RichText. These are real components some apps need; they belong in v2 stdlib (`production/v2/07-stdlib-v2.md§7.2-7.3`); shipping a half-baked version in v1 would either embarrass us or get used in ways we'd have to support.
- **A canonical state management library.** `production/ecosystem/07` recommends a `store` primitive layered on signals. We agree. But it's a Solid-extension question that lives in `08-framework-layer/`, not in stdlib. Stdlib will *use* whatever store primitive the framework epic settles on.
- **An animation library.** Per `production/ecosystem/05`, animations live in a separate `motion/` package, hooked into the scheduler. That's a v1.1 stdlib package — it's important, but it's not blocking the v1 ship, and it has design dependencies (gesture arena, scroll-linked semantics) that aren't ready.
- **A SaaS marketplace.** Per `third-party-curation.md`, this is v3+ if ever. v1.0 ships URL+sha install via `carbon plugin add`. v1.5 ships a curated index. v2 ships trust badges. A real marketplace with accounts and uploads is a different shape of business and we're not picking up that bill in v1.

These deferrals are not rejections. They're sequencing. Saying "we ship rich text in v2" is more honest than shipping a v1 rich text component that we'll have to break in v2 anyway.

## How this epic relates to other epics

- **`02-binary-size-and-cold-start/`**: every plugin we ship is a separate download, not part of the kernel. Stdlib decisions affect plugin sprawl, not kernel size. But "every app pulls in the same five plugins" is the failure mode that undermines Bet 1, so the stdlib has to choose plugins narrowly enough that the median app doesn't end up at Tauri's deployed-app size.
- **`03-plugin-system/`**: the first-party plugins are the canonical examples that the plugin ABI has to support. If we can't write `@carbon/plugin-sqlite` cleanly against our own ABI, the ABI is wrong. The first-party set is the integration test for plugin-system decisions.
- **`04-security-and-capabilities/`**: every first-party plugin declares capabilities. The capability surface of the first-party set is the corpus that capability codegen has to handle smoothly. If `@carbon/plugin-fs` ends up declaring `fs.read: paths=["**"]` because path-scoping is too painful, Bet 4 is in trouble.
- **`07-renderer/`** and **`08-framework-layer/`**: the components live on top of whatever renderer and framework we settle on. If the framework choice changes (Solid vs Char), the component implementations change, but the component *surface* is largely framework-agnostic.
- **`15-documentation-and-onboarding/`**: every stdlib component needs a runnable example. Templates are the entry point. The docs site is where the surface gets explained. Stdlib without docs is a stdlib nobody can use; the v1.0 commitment is "every component has a doc page with a runnable example."

## Reading order

If you want to make any decision in this epic, start with `first-party-plugins.md`. It's the CHOICE document and most of the others depend on it.

If you're trying to understand the v1.0 surface holistically, read `v1-component-set.md` first, then `first-party-plugins.md`, then `templates.md` for how it all gets to the developer.

If you're focused on long-term ecosystem stewardship — what happens after v1 when third parties start shipping things — read `third-party-curation.md`.

## Status snapshot

What works today: the four reference plugins (`carbon-canvas`, `carbon-image`, `carbon-audio`, `carbon-extract`) exist and demonstrate the ABI. None of them are `@carbon/*` namespaced or shipped as stable. There are no v1 stdlib components — no `<Button>`, no `<Input>`, no `<Router>`. There is no theming layer. There is no `carbon plugin add @carbon/plugin-fs` flow because the plugin doesn't exist.

What's missing: essentially the entire stdlib. The v1 component set is six weeks of work per the source material's STDLIB-1 estimate. The first-party plugin set is 10–12 weeks across all 10 plugins. Templates are a week. The curated index is a week of registry plumbing. We have not started.

What's the biggest risk: scope creep. Every component anyone proposes for v1 sounds reasonable in isolation. The collective effect of saying yes to all of them is a Solid + Material UI + Tauri-shape stdlib that takes 12 months to ship. The discipline is to pick the floor — what every app *really* needs — and ship that, on time, well.

## What v1.0 success looks like

- The `v1-component-set.md` set ships as `@carbon/stdlib`, tree-shakeable, with TypeScript types, with documentation, with runnable examples.
- The `first-party-plugins.md` 10 plugins exist as `@carbon/plugin-*` packages, signed by the carbon-native team, installable via `carbon plugin add`, each with capability declarations and tests.
- The three v1 templates (`minimal`, `with-plugin`, `devtool-app`) are scaffoldable from `carbon create`, build cleanly on first try, and produce a running app.
- A counter-app and a small devtool-shape app build with stdlib only, no third-party UI dependencies.
- The curated third-party index spec exists (even if the index itself is empty at v1.0, populated by v1.5).

If we hit those, "the box is full enough that someone can ship a real app on day one without going shopping" is true. That's the bar.

## Open sub-questions

1. **Does `@carbon/stdlib` ship as one package or one package per category?** Single package is simpler for tree-shaking; per-category (`@carbon/stdlib-layout`, `@carbon/stdlib-form`) is finer-grained for versioning. The tradeoff matches Solid's own choice (`solid-js` is one package; `solid-router` is separate). Probably one package; revisit if it grows past ~50 components.
2. **Who owns each first-party plugin maintenance-wise?** A plugin without a designated maintainer is a future deprecation. The v2 ecosystem doc (`production/v2/11-ecosystem-maturity.md§11.2`) calls this out. We need to decide who's on the hook for each before we ship them.
3. **What's the deprecation policy for stdlib components and first-party plugins?** Once we ship `<Slider>` and an app depends on it, removing it is a major-version break. The v1.0 commitment is implicit — we're committing to support these as long as v1.x is alive. Make this explicit in `versioning-policy.md` per the cross-cutting note in `roadmap/README.md`.
4. **Do stdlib components ship platform-specific variants?** The `mode: "platform" | "material" | "carbon"` proposal in `production/ecosystem/05` is real. v1.0 probably ships one design language ("carbon") with platform niceties layered on; full platform-mode variants are v1.5+.
