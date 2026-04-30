# carbon-native docs

One-page index. The top-level [`README.md`](../README.md) is the front door
for new readers; this folder is where the deeper material lives.

## Curated docs (read these)

| File | What it is |
|---|---|
| [`OVERVIEW.md`](OVERVIEW.md) | Canonical "how it all fits together" — read top-to-bottom once. |
| [`ARCHITECTURE_RULES.md`](ARCHITECTURE_RULES.md) | The four-layer rules + decision tree. The single source of truth for "where does this feature belong?" |
| [`BUILD_PLUGINS.md`](BUILD_PLUGINS.md) | Layer 4 (build-time) plugins — the `carbon:*` import chain, plugin order, how to add one. |
| [`NATIVE_BINDINGS.md`](NATIVE_BINDINGS.md) | What npm / native module patterns work in QuickJS. Why `.node` and `bun:ffi` don't, what does. |
| [`PLUGIN_LOADER.md`](PLUGIN_LOADER.md) | Runtime-side plugin loader — lifecycle hooks, capability checks, troubleshooting. |
| [`PLUGIN_AUTHOR_GUIDE.md`](PLUGIN_AUTHOR_GUIDE.md) | Writing a Layer 2 native plugin (Rust / Zig / C). Companion to `packages/carbon-sdk/README.md`. |
| [`PLUGIN_MARKETPLACE.md`](PLUGIN_MARKETPLACE.md) | Design doc for distribution, versioning, `carbon add <plugin>`. |
| [`BENCHMARKS.md`](BENCHMARKS.md) | Cross-stack numbers vs Tauri / Electron / Electrobun. As-of dated. |

## Sub-folders

- [`history/`](history/) — phase-by-phase implementation records. Useful for
  "why did we do it this way?" archaeology, not as current reference.
  Contains the PHASE1/1.5/2/3 docs, audio/image/term implementation
  records, GPU plan, CLI startup investigation, HMR design notes, the
  Vite-replacement writeup, the first-paint and sub-1 MB research.
- [`paths/`](paths/) — supporting assets (screenshots, raw bench output)
  referenced from `history/` docs. Markdown moved into `history/`; PNGs
  and `.txt` raw outputs stayed here so the historical references still
  resolve.

## Outside this folder

- [`../README.md`](../README.md) — top-level orientation
- [`../packages/carbon-sdk/README.md`](../packages/carbon-sdk/README.md) — full plugin SDK reference (Rust + Zig + C)
- [`../cli/README.md`](../cli/README.md) — CLI two-path setup (Rust dispatch + bun fallback)
- [`../runtimes/mini/`](../runtimes/mini/) — the kernel binary (Layer 1)
- [`../runtimes/webview2/`](../runtimes/webview2/) — WebView2 backend
- [`../runtimes/term/`](../runtimes/term/) — terminal-UI backend
- [`../packages/`](../packages/) — JS, Vite plugins, and built-in native plugins

## Reading order suggestions

**New contributor.** `../README.md` → `OVERVIEW.md` → `ARCHITECTURE_RULES.md`
→ skim relevant subsystem doc.

**Writing a native plugin.** `ARCHITECTURE_RULES.md` (so you know why
Layer 2 exists) → `PLUGIN_AUTHOR_GUIDE.md` → `PLUGIN_LOADER.md` →
`packages/carbon-sdk/README.md`.

**Writing a build-time transform.** `ARCHITECTURE_RULES.md` →
`BUILD_PLUGINS.md`.

**Evaluating carbon-native vs Tauri / Electron.** `../README.md` →
`BENCHMARKS.md` → `OVERVIEW.md` § 8.

**Adding a new built-in capability to the runtime.** Stop. Read
`ARCHITECTURE_RULES.md` Layer 1 first; almost certainly you want a plugin
instead.
