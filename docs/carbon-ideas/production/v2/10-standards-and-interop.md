# Standards and Interoperability

Carbon stops being a closed system. v2 speaks the protocols enterprise tooling already uses.

## 10.1 OpenTelemetry out of the box

**Goal.** A Carbon app emits OTLP traces, metrics, and logs to any OTel collector with one config line.

**What ships.**
- The `@carbon/otel` package (already specced in v1 polish) is promoted to first-party, included by default.
- `carbon.config.ts → telemetry.otel = { endpoint: "http://localhost:4317" }` enables OTLP export.
- Engine traces (frame, FFI, plugin call) are mapped to OTel spans with stable attribute names: `carbon.frame.id`, `carbon.plugin.name`, `carbon.window.id`.
- Metrics: frame budget, GPU memory, IPC latency exposed as OTel metrics.
- The `@needs("telemetry:emit")` capability gates app-level emission; engine-level emission is gated by config (no per-app override required).

**Why now.** Enterprise pickup wants this; v1 has the trace/metric streams internally but no export.

**Risks.** Trace cardinality blows up. Mitigation: sampling defaults to 1% of frames, 100% of errors.

**Effort.** S.

## 10.2 W3C-compatible accessibility tree

**Goal.** Screen readers, automated AX tools, and OS accessibility APIs (UIA, AX, AT-SPI) see Carbon apps the same way they see native apps.

**What ships.**
- The scene graph maintains a parallel AX tree built via the `accesskit` crate (same approach as Egui, Dioxus, Slint).
- Char components declare AX role + name + state via props (`role`, `aria-label`, `aria-checked` etc.; v1 ecosystem doc lists these).
- Updates are diffed and pushed to the OS via accesskit's platform adapters.
- Stdlib v2 components (RichText, Table, CodeEditor) ship accessible-by-default.

**Why now.** Without this, Carbon apps fail enterprise procurement and Section 508 reviews.

**Risks.** Custom widgets need careful AX modelling. Mitigation: the AX tree is reflected in devtools v2; an `--audit-ax` flag in `carbon doctor` runs heuristics (every focusable node has a name, etc.).

**Effort.** L.

## 10.3 LSP for non-VS-Code editors

**Goal.** Neovim, JetBrains, Helix, Zed users get the same IDE experience as VS Code users.

**What ships.**
- `carbon-lsp` binary: speaks LSP, wraps the Babel DSL pipeline + `tsserver` via tsserver-protocol bridge.
- DSL-aware: completion on `native fn` resolves to plugin commands; hover on `@needs(...)` shows the lockfile state; go-to-def on a `worker fn` opens the worker boundary contract.
- Diagnostics for: undeclared capabilities, mismatched plugin versions, unflattened `draw` blocks (perf hint), under-declared `@needs`.
- Editor configs published for Neovim (`nvim-lspconfig`), Helix (built-in once language is registered), JetBrains (small plugin), Zed (extension).

**Why now.** v1 shipped a VS Code extension. LSP factoring lets the same logic serve everyone.

**Risks.** TS language features (rename across files, organise imports) are non-trivial to surface through a wrapping LSP. Mitigation: forward TS-LSP messages transparently; only intercept Carbon-specific ranges.

**Effort.** L.

## 10.4 CDP-shaped devtools protocol

**Goal.** Existing tools that speak Chrome DevTools Protocol (VS Code's JS debugger, Chrome DevTools front-end, Playwright's tracer) attach to Carbon apps and Just Work.

**What ships.**
- Devtools v2's transport (item 6.4) speaks a CDP subset: `Debugger.*`, `Runtime.*`, `Profiler.*`, `Console.*`.
- Carbon-specific extensions live under a `Carbon.*` namespace (e.g. `Carbon.getSceneGraph`, `Carbon.getCommitTrace`), discoverable by clients but not required.
- Documented as a stable protocol; CDP-version-tracked.
- Implication: VS Code's "Attach to Node" debugger works against `carbon dev` with a launch.json snippet.

**Why now.** Custom protocol → custom tooling → ecosystem dies. CDP is the ambient standard.

**Risks.** CDP is huge; we implement a subset. Mitigation: feature-flag every CDP method; clients can probe `Carbon.getSupportedMethods`.

**Effort.** L (overlaps with 6.4).

## 10.5 Carbon ↔ web standards mapping

For docs and onboarding, v2 publishes a one-page mapping:

| Web standard | Carbon analogue |
|---|---|
| ARIA roles | `role` prop, AX tree (10.2) |
| `MutationObserver` | scene-graph diff stream (6.2) |
| `requestAnimationFrame` | `effect.frame` (2.3) |
| `IntersectionObserver` | layout-aware reactivity (1.3) |
| `scroll-timeline` | scroll-linked animation (7.6) |
| Web Workers | `worker fn` (v1) |
| Service Workers | (no analogue; out of scope) |
| Permissions API | `@needs` + capability lockfile |

This is documentation, not code; sized at S.

## 10.6 Effort summary

| Item | Effort |
|---|---|
| OTel | S |
| AX tree | L |
| LSP | L |
| CDP devtools | L (shared with 6.4) |
| Standards mapping doc | S |
