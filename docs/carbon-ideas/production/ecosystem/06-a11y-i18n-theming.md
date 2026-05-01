# Accessibility, Internationalization, Theming

## Why this is Tier 0

This is the file that justifies Tier 0 most directly. **Tauri gets a11y for free** because the webview hands a real AX tree to the OS. Carbon does not. If Carbon ships without a screen-reader story, government, healthcare, finance, and education are off the table — and increasingly, EU regulation makes them off the table for everyone.

## Accessibility

**Recommendation: adopt the AccessKit model.** AccessKit (used by egui, Slint, Bevy) is a Rust crate that exposes a platform-neutral AX tree and adapters for UIA (Windows), AX API (macOS), and AT-SPI (Linux). It is the only sane option for a custom-renderer framework that doesn't want to write three OS-specific AX shims.

Architecture:

```
Char component tree
       │
       │ each component declares: role, label, value, state, actions
       ▼
Char a11y adapter ──── builds ───► AccessKit tree
                                          │
                                          ▼
                                  OS AX adapter (UIA/AX/AT-SPI)
                                          │
                                          ▼
                                  Screen reader / OS AT
```

Component contract:

```ts
function Toggle(props) {
  return view({
    a11y: {
      role: "switch",
      label: props.label,
      checked: () => props.value(),
      onActivate: () => props.onChange(!props.value()),
    },
    // ... visual children
  });
}
```

The `a11y` field is mandatory on focusable components. Lint rule (doc 03) errors if missing. Stdlib components fill it in for users; custom components must.

**Keyboard nav** is part of the same system: focus order derives from the AX tree, not from component creation order. Tab/Shift-Tab + arrow keys for grids/lists are stdlib defaults.

## Internationalization

**Recommendation: ICU MessageFormat 2.0, ship the ICU library, do not roll your own.** i18n is one of those domains where naive solutions accumulate sadness; just use ICU. The runtime bundles `icu4x` (Rust, modular, designed for embedding — Mozilla and Google's collaborative replacement for ICU4C/ICU4J).

```ts
const t = useT();
text(t("inbox.unread", { count: unreadCount() }));
```

Messages live in `locales/<lang>.ftl` (Fluent — Mozilla's MessageFormat 2 superset, well-suited to UI strings; Project Fluent has the best plural/gender story in the wild). The build extracts message keys for diff-against-translations checks.

**RTL/BiDi.** Skia's Paragraph API + ICU BiDi handles this if you let it. The framework's layout layer must respect logical (start/end) vs physical (left/right) properties — adopt this from day one or pay forever.

## Theming

**Recommendation: design tokens, hierarchical, signal-backed.**

```ts
const tokens = {
  color: { bg: { primary: "#fff", inverse: "#000" }, ... },
  space: { xs: 4, sm: 8, md: 16, ... },
  radius: { sm: 4, md: 8, full: 9999 },
  type: { body: { size: 14, leading: 20, family: "Inter" }, ... },
};
```

Tokens are signals; switching theme = swapping the root token signal; everything reactive re-derives. Dark mode is a token swap, not a CSS query. This is closer to Tamagui/Stitches than to CSS variables, and it composes with reactivity for free.

**Platform themes** ship as token presets: `themePlatform()` resolves to macOS/Windows/Linux defaults at startup. Apps override per-component or globally.

## Pillar location

```
a11y/             # accesskit adapter, focus manager, AT-SPI integration
i18n/             # icu4x bindings, fluent loader, message extraction CLI
theming/          # token primitives, default themes, platform presets
```

All three are separate packages because they evolve independently and have different platform coupling.

## v1 vs later

**v1:** AccessKit adapter, `a11y` field on stdlib, keyboard nav, ICU/Fluent, RTL, tokens + dark mode, macOS/Windows platform themes.
**Later:** voice control, switch control, magnification API, complex BiDi (Hebrew with embedded Latin), Linux platform theme tracking GTK/Qt, theme animation transitions.

## Risks & dependencies

- AccessKit is young; expect to upstream fixes. Budget for it.
- ICU4X binary size — strip aggressively; ship per-locale data files instead of one fat blob.
- RTL bugs are silent and expensive; audit stdlib components in CI with a Pseudo-RTL test mode.
- Depends on: stdlib (05) consuming tokens, testing (02) running with screen-reader assertions.
