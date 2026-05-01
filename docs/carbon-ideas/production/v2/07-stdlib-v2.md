# Stdlib v2

A real ecosystem doesn't reinvent the same six primitives. v2 ships them.

Each primitive is a Char component (or set of components) plus a small native plugin where unavoidable. All under `@carbon/stdlib`, tree-shakeable, individually importable.

## 7.1 Rich text editor primitive

**Goal.** A correct, accessible, contenteditable-equivalent that doesn't depend on a webview.

**What ships.**
- `RichText` component: piece-table backed, bidirectional text (ICU BiDi), IME composition support per platform, undo/redo with grouping.
- Selection model: anchors are byte-stable; collaborative-friendly (CRDT-ready, but not CRDT by default).
- Styling via inline marks (bold, italic, link) and block types (paragraph, heading, list).
- Rendered via Skia text shaping (`skparagraph`); accessibility tree exposes the document structure (item 10.2).

**Why now.** Without this, every Carbon app that needs more than a `<TextField>` reaches for a webview.

**Risks.** Text shaping correctness (BiDi, complex scripts). Mitigation: lean on `skparagraph`; ship test corpus from W3C, Unicode CLDR.

**Effort.** L.

## 7.2 Terminal primitive

**Goal.** A working terminal emulator widget (~vt100/xterm subset) suitable for embedding a shell or a REPL.

**What ships.**
- `Terminal` component backed by a small Rust plugin that wraps a pty (`portable-pty` crate).
- Rendering: glyph atlas (uses 1.4's GPU draw cache), 60 fps redraw under continuous output.
- Escape-sequence parser via `vte` crate.
- Optional: Unicode-aware (combining marks, double-width).

**Why now.** Devtools v2 wants an inline terminal; codespace-style apps want one too. Implementing it once is cheap if the asset/draw machinery is ready.

**Risks.** Spec coverage (xterm has many escape sequences). Mitigation: ship a "compat profile" reporting which sequences are honoured; users can extend via plugin.

**Effort.** M.

## 7.3 Code editor primitive

**Goal.** Embeddable code editor with syntax highlighting, autocomplete hooks, and LSP capability — without bundling a webview.

**What ships.**
- `CodeEditor` component built on `RichText` (7.1) plus a tokenizer host.
- Tokenizer plugin slot: by default, `tree-sitter` via a native plugin. Per-language grammars are dynamically loaded.
- LSP client built into the stdlib (item 10.3): `CodeEditor` accepts an LSP endpoint and surfaces diagnostics, completions, hover.
- Theming via Carbon's theme tokens (already in v1 ecosystem).

**Why now.** Same justification as 7.1; once rich text exists, code editor is a layer over it.

**Risks.** Tree-sitter grammar size. Mitigation: grammars are content-addressed assets, downloaded on demand from the asset CDN (item 10.3).

**Effort.** L.

## 7.4 Virtualised table with sticky headers + frozen columns

**Goal.** 1M-row table at 60 fps, sticky headers, frozen left columns, with column resize/reorder.

**What ships.**
- `Table` component: row windowing, column virtualisation, sticky region as a separate scene-graph layer (so it composites without re-laying-out).
- Built-in: sort, filter, group, multi-select (with Shift/Cmd semantics).
- Slots for cell renderers; default text renderer uses `skparagraph` for proper truncation.
- Drag-and-drop column reordering (uses 7.5).

**Why now.** Enterprise apps (a v2 audience) demand this; absence in v1 is the single most common "where's X?" question.

**Risks.** Sticky-region compositing on integrated GPUs. Mitigation: layer cap of 8 sticky regions; overflow falls back to single-pass.

**Effort.** L.

## 7.5 Drag-and-drop framework

**Goal.** Cross-window, OS-aware DnD with type-checked payloads.

**What ships.**
- `useDrag(payload, options)` and `useDrop(types, handler)` hooks.
- Types are TS types lifted to runtime tags; `useDrop<File | TodoItem>` rejects payloads of other types automatically.
- OS integration: drops from Finder/Explorer arrive as `File` payloads; drags out to OS produce platform-native data (with the user's OS-permission-mediated capability).
- Cross-window: works between windows of the same app via shared signals (5.3); between apps via OS clipboard/DnD APIs.

**Why now.** Multi-window (item 5) is the substrate; without DnD multi-window apps feel inert.

**Risks.** OS APIs diverge. Mitigation: a small native plugin per platform (already shipped as part of the first-party plugin set, item 11.2).

**Effort.** M.

## 7.6 Scroll-linked animation

**Goal.** "Header shrinks as you scroll", "parallax background", "progress dot follows scroll" without `requestAnimationFrame` ceremony.

**What ships.**
- `useScrollLinked(scrollSignal, [from, to], output)` returns a derived signal mapped to scroll progress.
- Combined with effect.paint (1.3), the animation is GPU-only when the mapped property is a transform/opacity.
- Snap points and inertia: `Scroll` container exposes a continuous progress signal *and* a snapped-to-step signal.
- Browser-style `scroll-timeline` semantics where applicable; we adopt the W3C names so docs translate.

**Why now.** Stdlib without expressive scroll is anaemic. Char's scheduler now coalesces per-frame, making smooth scroll-linked animation cheap.

**Risks.** Coupling scroll position to layout creates feedback loops. Mitigation: scroll signals are read-only outside the scroll container; deriving back into layout requires opt-in.

**Effort.** M.

## 7.7 Stdlib summary

| Primitive | Plugins | Sizing |
|---|---|---|
| RichText | none (skparagraph) | L |
| Terminal | `@carbon/plugin-pty` | M |
| CodeEditor | `@carbon/plugin-tree-sitter`, `@carbon/plugin-lsp` | L |
| Table | none | L |
| DnD | platform plugins (item 11.2) | M |
| ScrollLinked | none | M |
