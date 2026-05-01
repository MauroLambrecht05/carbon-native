# Bad Practises — Building a Tauri-like Clone, Differently

> Companion to `production/tauri-reference/08-pain-points.md` and `findings/01-runtime-optimization.md`. Where those describe what Tauri does and where it hurts, this folder describes what *not* to do when building the next iteration — and what "more native, less webview" buys you in exchange.

The framing throughout: every document lists **anti-patterns** (what would be a bad idea), the **why** (the failure mode it produces), and a **better path** (what we should do instead in the new runtime). No item is included unless it is actionable for design choices already on the table in `framework/`, `production/long-roadmap/`, and `findings/`.

## Files

1. [Architecture anti-patterns](01-architecture-bad-practices.md) — process model, layering, scope creep, premature plugin systems.
2. [IPC bridge anti-patterns](02-ipc-bridge-bad-practices.md) — JSON-everywhere, sync-over-async, missing backpressure, fan-out events.
3. [WebView vs native rendering](03-webview-and-native-rendering.md) — when the OS webview is the wrong default, and what going Skia/Vello actually costs.
4. [Native integration anti-patterns](04-native-integration-bad-practices.md) — fake-native widgets, IME / a11y / DPI shortcuts, main-thread violations.
5. [Rust host coding anti-patterns](05-rust-coding-bad-practices.md) — `unwrap` everywhere, locks across awaits, oversized async runtimes, allocator churn.
6. [Build & distribution anti-patterns](06-build-distribution-bad-practices.md) — bundler shortcuts, signing/notarization mistakes, updater foot-guns.
7. [Security anti-patterns](07-security-bad-practices.md) — open IPC surface, capability sprawl, plugin trust, supply chain.
8. [Improvements over Tauri](08-improvements-over-tauri.md) — concrete deltas worth building: zero-copy IPC, Skia-default, capability codegen, hermetic cross-builds.

## Reading order

If you read one, read `01` and `08` together — `01` lists the traps, `08` is the positive shape. Files 2–7 are the depth on each axis.

## Conventions

- "Tauri" without a version means Tauri 2.x as of 2026.
- "We" / "the runtime" means the project being built in this workspace.
- Code blocks are illustrative, not copy-paste.
- Numbers (memory, ms) come from `findings/01-runtime-optimization.md` unless cited otherwise.
