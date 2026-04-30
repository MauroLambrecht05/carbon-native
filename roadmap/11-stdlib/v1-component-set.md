# The v1 component set

This file describes the components that ship as `@carbon/stdlib` at v1.0. It's a feature brief, not a CHOICE — the question of *which* components ship at v1 is settled by working backwards from "what every desktop app actually needs," not by picking from a menu of options. The interesting decisions are at the margins (does the v1 list include a Combobox? does it include a Menubar? does theming take CSS variables or signals?), and those are flagged inline.

The job of this file is to be specific enough that someone planning the work knows what they're building, and someone reviewing the v1.0 stdlib knows whether we shipped what we said we would.

## What "v1 stdlib" means

A set of TypeScript + JSX components, importable from `@carbon/stdlib`, with the following properties:

1. **Pure code, no native plugin.** Every v1 component renders by composing JSX intrinsics that the kernel already exposes (the painted node, the layout box, the input region). No component requires a native plugin to render. A few components — the file dialog, the notification — have *behaviours* that need plugins (the file picker is a native OS dialog), but those are not stdlib components per se; they're plugin APIs that components might call. The line between "component" and "plugin API the component wraps" matters for our size budget.
2. **Tree-shakeable.** Importing `<Button>` does not pull in `<VirtualFor>`. We ship the package as ESM with `sideEffects: false` (or with a hand-curated sideEffects list) so the bundler drops what the app doesn't use. This matters because the bundle gets bytecode-compiled and shipped to the user; an app that only uses three components shouldn't pay for fifty.
3. **Accessible by default.** Every component declares its semantic role, label, state, and actions. The AccessKit wiring (per `07-renderer/accesskit-strategy.md`) reads these declarations and turns them into a real AX tree. There's a hard rule: a focusable component without an `a11y` declaration is a lint error.
4. **Theming-aware.** Every visual property derives from a theme token. There are no hard-coded colours, no hard-coded paddings. Switching theme is a token swap.
5. **Documented.** Every component has a runnable example, a props table, an accessibility note, and a list of theme tokens it uses. This is the docs commitment that turns "a stdlib exists" into "a stdlib developers can use."

The set is broken into five categories: layout, form, navigation, lists, and theming. Each is below.

## Layout primitives

The layout primitives are the geometric scaffolding everything else sits inside. They wrap the Taffy layout engine in JSX components that compose. The set is small on purpose — Taffy can do everything CSS flexbox/grid can do, but we ship three named patterns so the developer doesn't write flex props from scratch every time.

**`<Stack>`** — vertical or horizontal stack of children with consistent gap. Maps to `display: flex` in flex direction. Props: `direction` ("row" | "column"), `gap` (theme-token reference), `align` ("start" | "center" | "end" | "stretch"), `justify` (same options plus "space-between" / "space-around"). This is the workhorse. Probably 80% of stdlib-using layouts are nested stacks.

**`<Grid>`** — CSS grid wrapper. Props: `columns` (template string or number), `rows` (template string or number), `gap`, `placeAreas` (named-area template). Maps to Taffy's grid mode. This is the "I need a sidebar plus a main area plus a footer" pattern.

**`<Split>`** — resizable split pane. Two children, one orientation, a draggable splitter. Persists the split position (locally per app — this needs an API decision: do we provide a `key` prop for the persistence, or do we expect the app to manage it?). This is the "left panel / main area" pattern that every IDE and file manager uses. There's no clean Taffy primitive for "draggable splitter" so this is a small custom layout that wraps Taffy.

**Margin question.** Two layout patterns are *almost* shippable as v1 but defer:

- A `<Float>` / `<Absolute>` primitive for popover-like positioning. The use case is real (tooltips, dropdowns, autocomplete suggestions) but it overlaps with what Solid's `<Portal>` does, and our portal/layer story isn't settled. Defer to v1.1.
- A `<Sidebar>` primitive that has explicit collapse/expand behaviour, sticky resize, and a per-platform default width. This is the thing every app reinvents. It's also the thing every design system has subtle disagreements about. Defer to v1.1 or rely on `<Split>` plus persistence for v1.

That gives v1 a layout set of three components: `Stack`, `Grid`, `Split`. About 4 KB of JS after tree-shaking and minification, per back-of-envelope. The Vite-style component patterns from the wider JS ecosystem are the model — Radix and Tamagui both keep layout primitives this small.

## Form primitives

The set every CRUD app needs. These are the components where the source material's STDLIB-1 (`_archive/00-triage-synthesis.md§5.G`) sets the floor.

**`<Input>`** — single-line text input. Props: `value` (signal), `onChange`, `placeholder`, `type` ("text" | "password" | "email" | "number"), `disabled`, `readonly`, `error` (string or boolean for invalid state), `label`. The label is a separate `<label>` rendered with the input — accessibility integration treats the label as the accessible name.

**`<Textarea>`** — multi-line text input. Same surface as `<Input>` minus `type`. Resize behaviour is platform-dependent (macOS allows mouse-resize, Windows doesn't by default). Defer the rich text editor (`<RichText>`) explicitly to v2 per `production/v2/07-stdlib-v2.md§7.1`.

**`<Select>`** — dropdown select. Props: `value`, `onChange`, `options` (array of `{ value, label }`), `placeholder`, `disabled`. The dropdown is rendered as an in-app popover (not the OS-native `<select>`); platform mismatch is the price for consistent appearance. The keyboard nav (Tab, arrows, Enter, Esc) is mandatory. AccessKit role: `combobox`.

**`<Checkbox>`** — single boolean checkbox. Props: `checked` (signal), `onChange`, `label`, `disabled`, `indeterminate`. AccessKit role: `checkbox`.

**`<Radio>` and `<RadioGroup>`** — radio buttons. Props on `<RadioGroup>`: `value`, `onChange`, `name`. Props on `<Radio>`: `value`, `label`, `disabled`. AccessKit role: `radiogroup` / `radio`.

**`<Slider>`** — numeric slider. Props: `value`, `onChange`, `min`, `max`, `step`, `disabled`, `orientation` ("horizontal" | "vertical"). AccessKit role: `slider` with `valuemin`, `valuemax`, `valuenow`. Drag interaction matters for keyboard users — left/right arrows step, Home/End jump to bounds.

**`<Button>`** — clickable button. Props: `onPress`, `variant` ("primary" | "secondary" | "ghost" | "destructive"), `size` ("sm" | "md" | "lg"), `disabled`, `loading`. The variant set is small and opinionated; design systems with twenty button variants suffer for it. AccessKit role: `button`.

**`<Form>`** — form wrapper that coordinates the children. Props: `onSubmit`, `validate` (per-field or whole-form). Provides a context where children can register validity. The submit button (`<Button type="submit">`) only fires `onSubmit` when validation passes. This is the part where most stdlibs either ship something heavyweight (`react-hook-form`-shape) or punt entirely. We ship a small coordinator that doesn't invent a new state-management library; field state lives in signals the user passes in.

That's eight form components. About 8–12 KB of JS after tree-shake. The set deliberately excludes:

- **Combobox** (autocomplete-shape input). Real demand, but it's three components in a trench coat (input + popover + virtualised list); defer to v1.1.
- **Date picker / time picker**. Notoriously hard to get right (locale, timezone, calendar conventions). Every framework either ships a bad one or doesn't ship one. Defer.
- **File input** (the `<input type="file">` equivalent). Replaced by the file dialog plugin (`@carbon/plugin-dialog`) which is more idiomatic for desktop apps anyway.
- **Color picker, rich text editor, number stepper with mouse-wheel**. Each of these is a specialty component that an app that needs it can install from a third-party package once we have a curated index. Stdlib should not be where these accumulate.

## Navigation

This is the category that has the most v1-vs-v1.1 tension, because navigation in a desktop app is tied to multi-window, and multi-window is explicitly not v1 default per `00-the-frame/`.

**`<Router>`** — single-window router. The model is roughly Solid's `solid-router` (which is a fine prior art to lean on). Routes are declared as JSX:

```tsx
<Router>
  <Route path="/" component={Home} />
  <Route path="/projects/:id" component={Project} />
  <Route path="/settings" component={Settings} />
</Router>
```

Programmatic API: `useNavigate()`, `useParams()`, `useLocation()`. URL syncs with the window's deep-link scheme (`carbon://app/projects/123`) so OS deep-links route correctly. State preservation across navigation: each route component mounts/unmounts; preserving state across navigation is the app's responsibility (via signals living above the router).

**`<Link>`** — declarative navigation. Props: `to` (path), `replace` (boolean). Renders as a focusable, clickable region. Plus `useNavigate()` for programmatic navigation.

**`<Tabs>`** — tab navigation pattern. Props on `<Tabs>`: `value`, `onChange`. Children: `<Tab value="x">Label</Tab>` for the tab strip, `<TabPanel value="x">Content</TabPanel>` for the body. Keyboard nav (Tab to enter strip, arrows to move between tabs, Enter to activate) is mandatory.

**`<NavSidebar>`** — sidebar navigation pattern. List of items, currently-selected indicator, group/heading support. Renders inside a `<Stack>` typically. This is where we standardise the "left rail of nav links" pattern that every IDE-shape app reinvents.

What v1 explicitly does not include:

- **Multi-window router.** Per `production/ecosystem/07`, this is the file-based-router-with-windows-as-folders pattern. It's powerful but it's a v1.1 commitment; v1.0 ships single-window only. Apps that need multi-window in v1.0 use the underlying window plugin API directly.
- **Stack navigator** (mobile-style push/pop). Not a desktop pattern, even on macOS where it's vaguely available. Defer indefinitely; if mobile happens (`12-mobile-migration/`), revisit.
- **Modal manager / toast manager / overlay layer**. The v1 form components include implicit dialogs (the `<Select>` popover), but we don't ship a top-level modal/toast manager. Defer to v1.1 once the layering question is settled.

The four navigation components are about 6 KB of JS. The router itself dominates; the rest are thin.

## Lists — the make-or-break component

Per `production/ecosystem/05`: **"if the framework can't render a 100k-row list at 60fps, no one will use it for real apps."** The virtualised list is the single component that determines whether real apps can use carbon-native at all. If we ship without it, every app developer eventually hits the wall and either reinvents virtualisation badly or leaves.

**`<VirtualFor>`** — windowed list. Props: `each` (array signal), `itemSize` (fixed size in pixels, or `"auto"` for measure-then-render), `overscan` (number of off-screen rows to render). Renders only the visible window plus overscan, recycles rows on scroll. The Rust side knows about row indices and only constructs Solid component instances for visible rows — this is one of the few cases where the framework, the renderer, and the stdlib must co-design (per `production/ecosystem/05`).

```tsx
<VirtualFor each={items} itemSize={32}>
  {(item) => <Row data={item} />}
</VirtualFor>
```

There are real subtleties:

- **Variable-size rows** (where `itemSize="auto"`) require a measure-then-render pass. The standard approach (used by `react-virtual` / `tanstack-virtual` / Solid's `solid-virtual`) is: render off-screen, measure, then commit to the visible window. We follow the same.
- **Scroll-anchoring** when items are added above the viewport. Without it, the list jumps. This is hard in the general case; v1 ships best-effort (works for append, breaks for insert-at-top), and full scroll-anchoring is v1.1.
- **Sticky headers**. Real-world lists have section headers that stick. The composability here is not great — sticky-region rendering wants a separate scene-graph layer per `production/v2/07-stdlib-v2.md§7.4` (which scopes a full `<Table>` for v2). For v1, sticky headers are a "best effort, may have artifacts under load" feature on `<VirtualFor>`.
- **Drag-to-reorder, multi-select, group-by, expand/collapse**. All v1.1+. v1 ships scrollable + windowed + keyboard-nav (arrow keys, PgUp/Dn, Home/End). That's the floor.

Defer to v2: the full `<Table>` component (`production/v2/07-stdlib-v2.md§7.4`). A virtualised list is enough for v1; a full sticky-header / frozen-column / sortable / filterable table is a v2 commitment because it's six months of work and every component-library team underestimates it.

About 8 KB of JS for `<VirtualFor>` alone, depending on how clever the windowing gets. The Rust-side coordination doesn't add to JS bundle size but does add some kernel surface (probably one or two new JSX intrinsics) — this is a `07-renderer/` integration point.

## Theming

The theming layer is where stdlib decides what "design tokens" mean to a carbon-native app. The choice of mechanism matters because it ripples through every component.

**Tokens are signals.** A theme is a tree of signal-backed values:

```ts
const tokens = {
  color: {
    bg: { primary: signal("#fff"), inverse: signal("#000"), surface: signal("#fafafa") },
    text: { primary: signal("#0a0a0a"), muted: signal("#737373"), inverse: signal("#fff") },
    accent: signal("#3b82f6"),
    border: signal("#e5e5e5"),
  },
  space: { xs: signal(4), sm: signal(8), md: signal(16), lg: signal(24), xl: signal(40) },
  radius: { sm: signal(4), md: signal(8), lg: signal(12), full: signal(9999) },
  type: { body: { size: signal(14), leading: signal(20) }, heading: { size: signal(24), leading: signal(32) } },
};
```

Components consume tokens via a `useTokens()` hook (or via implicit context). Because tokens are signals, switching theme is a token swap and every component re-derives automatically. This matches the Tamagui / Stitches model rather than CSS variables, and composes with reactivity for free per `production/ecosystem/06`.

**Light, dark, system.** A `<ThemeProvider>` accepts a `mode` prop (`"light" | "dark" | "system"`) and a tokens map for each. `system` watches the OS's `prefers-color-scheme` (via a kernel API that the windowing layer exposes — every OS has one) and swaps accordingly.

**Platform niceties.** v1 ships one design language — `"carbon"` — with default light and dark token sets that look reasonable on every OS. Per-platform modes (`"platform-macos"`, `"platform-windows"`) where component visuals match the host OS conventions are a v1.5+ commitment. The infrastructure (modes, token override) is in v1; the platform-specific token sets are not.

**Hard rule.** Stdlib components MUST consume tokens. They MUST NOT hard-code colours, paddings, or font sizes. This is the only rule that, if we relax, retrofitting a theming layer later becomes painful — `production/ecosystem/06` calls this out specifically.

About 3 KB of JS for the theming infrastructure itself, plus whatever the default token sets weigh (a few hundred bytes).

## What's pointedly NOT in v1

The big absences. Each is deliberate.

**RichText.** Per `production/v2/07-stdlib-v2.md§7.1`, this is a v2 commitment. The reason for shipping it specifically in v2 and not v1: a correct rich text editor is a multi-month engineering project. BiDi, IME composition per platform, undo/redo with grouping, byte-stable selection anchors that are CRDT-ready, accessibility integration. Without this engineering, a half-baked RichText component is worse than no RichText component, because users will *use* the half-baked one and discover the brokenness only after they've shipped.

If we don't ship RichText, what do users do for "richer than `<Textarea>` but less than a full editor"? Two options. Option A: they reach for a webview, which violates everything we're trying to do. Option B: they install a third-party rich text component once the curated index exists. The v1 honest answer is "use `<Textarea>` and wait for v2." Anyone whose app needs rich text editing in 2025 should either use Tauri or wait for v2.

This is the single largest "we know it's not enough" gap in v1 stdlib. It's worth being explicit because the alternative — pretending we can ship a rushed RichText in v1 — wastes everyone's time.

**Code editor.** Same reason as RichText, plus a tokenizer / LSP dependency that we don't have. Defer to v2 per `production/v2/07-stdlib-v2.md§7.3`. v1 users with code-editor needs use a third-party Monaco/CodeMirror wrapper if one exists — but that requires a webview, which is a different conversation.

**Terminal emulator.** v2 (`production/v2/07-stdlib-v2.md§7.2`). The constituent parts — pty plugin, vt100 escape parser — aren't v1 work either. Apps that need an inline terminal in v1 are out of scope.

**Drag and drop.** v2 (`production/v2/07-stdlib-v2.md§7.5`). Cross-window DnD with type-safe payloads is a real design effort; v1.1 is the earliest plausible ship. v1 supports drop-from-OS (`<input type="file">` equivalent) only via the file dialog plugin.

**Animations.** Per `production/ecosystem/05`, animations live in a separate `motion/` package. We ship `motion/` at v1.1 with springs, tweens, and tap+pan gestures. The reason for not v1: the gesture arena (multi-touch conflict resolution) and scroll-linked semantics are design questions we haven't settled, and animations without those are too narrow to be useful.

What v1 ships instead for "the button needs to fade in": ad-hoc CSS transitions (or rather, CSS-shaped transitions on the rendered tiny-skia output, since we don't have CSS). A `transition` prop on the layout primitives that animates between layout states. Cheap to implement, narrow surface, gets people through to v1.1.

**Toast / notification / alert manager.** A top-level overlay coordinator. Real demand; the layering / portal / z-index story isn't settled enough to commit. Defer to v1.1.

## What about state management?

`production/ecosystem/07` recommends a small `store` primitive layered on signals. This is right, but it's not a stdlib component — it's a framework primitive, and it lives in `08-framework-layer/`. Stdlib components consume whatever store API the framework epic settles on; they don't ship their own.

Same for the routing-vs-state interaction: the router exposes location as a signal; component state lives in stores; the integration is pure Solid (or Char) idiom. No stdlib commitment beyond exposing the right signals.

## Total v1 stdlib JS weight

Approximate, after tree-shake and minification, before gzip:

- Layout: 4 KB
- Form: 10 KB
- Navigation: 6 KB
- Lists: 8 KB
- Theming: 3 KB
- Per-component a11y / focus / keyboard wiring (shared): 4 KB
- **Total: ~35 KB minified (~12 KB gzipped, ~8 KB after Brotli)**

For an app that uses, say, half the components, the actually-shipped weight after tree-shaking is around 15–20 KB minified. That fits comfortably inside the bundle budget — every app pays it, but it's the right amount to pay because every app uses these things.

Compare: Solid + solid-router is about 12 KB minified. React + ReactDOM is about 130 KB. Material UI is hundreds of KB.

## Effort estimate

The STDLIB-1 entry in `_archive/00-triage-synthesis.md` estimates 6 weeks (L). That's about right for the component work itself if we have the renderer and framework cooperating. The reality is closer to:

- Layout: 1 week.
- Form: 2 weeks (the validation coordination is fiddly).
- Navigation: 1.5 weeks (the URL / deep-link wiring is platform-specific).
- VirtualFor: 1.5 weeks (it's the hardest single component).
- Theming: 0.5 weeks.
- A11y wiring across all of the above: 1 week (interleaved with each component).
- Documentation + examples: 1 week (this never gets enough budget and it's why people complain about stdlibs).

That's about 8.5 person-weeks if done linearly. Realistically 2–3 engineers at 4–6 calendar weeks if work parallelises.

## Open sub-questions

1. **Does theming use signal-backed tokens or CSS-variable-shaped tokens?** Source material (`carbon-ideas/production/ecosystem/06`) recommends signals. Carbon-native doesn't have a CSS engine, so the question is whether we layer one or stay native. Native (signals) is simpler and faster; some developers will miss CSS familiarity. Probably go native and provide a migration cheat-sheet for CSS-variable expectations.
2. **`<Select>` popover: in-app render vs OS-native dropdown?** OS-native is more correct for accessibility and platform feel; in-app is consistent across OSes. Most cross-platform frameworks pick in-app. Probably the same here, with a note that this is a known accessibility tradeoff.
3. **Do we ship a `<Combobox>` in v1.0 or v1.1?** Real demand; building it requires settling popover/portal layering. v1.1 likely.
4. **Is `<Form>` the right shape, or do we let the framework's form story drive?** If `08-framework-layer/` settles on something opinionated about forms, stdlib defers to it. If not, the small coordinator described here ships.
5. **Per-platform component variants (mode prop) — v1 or v1.5?** The `mode: "platform" | "material" | "carbon"` proposal in `production/ecosystem/05` is real. v1 ships only `"carbon"`. v1.5 adds platform variants. v2 might add Material as a third option.
6. **Does `<VirtualFor>` get a Rust-side helper for windowing, or is it pure TS?** Pure TS is simpler; Rust-side coordination is faster for huge lists. The split between "the renderer knows about row indices" and "JS computes the window" is a `07-renderer/` integration question. Pure TS for v1 is the simplest commitment; Rust-assist is a v1.1 perf optimisation if profiling demands it.
