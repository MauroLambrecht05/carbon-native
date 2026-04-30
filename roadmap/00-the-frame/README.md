# 00 — The frame

Before anything else, this is what carbon-native **is** and what it explicitly **is not**. The rest of the roadmap only makes sense if these are settled. If you disagree with anything in this folder, every downstream initiative needs to be reconsidered through that disagreement.

## Why this folder exists separately

Most of the source material in `carbon-ideas/` was written by different authors at different times, and they don't always agree on the basic premise. Some docs assume carbon-native is a Tauri-shape framework with Skia-on-GPU rendering and V8. Others assume it's a webview embedder. Others assume it's a multi-framework runtime. **The actually-shipped code today is none of those things**, and treating any of those framings as canonical produces a roadmap that fights itself.

The four files in this folder pin down what carbon-native actually is, so the rest of the roadmap can lean on it without re-arguing the basics.

## Files

- **`what-we-are.md`** — the positive description. Tiny native runtime, CPU rasterizer, QuickJS, in-process plugins, capability codegen as the differentiator.
- **`what-we-are-not.md`** — the negative description. Not a webview. Not Skia/GPU. Not multi-framework. Not Electron-shape. Not Tauri-shape. The list of things people will assume we are and how to redirect that assumption.
- **`the-five-load-bearing-bets.md`** — the five things the project is betting will be true. If any of them turns out to be wrong, the project's premise breaks. These should be revisited before any major release.
- **`the-current-state.md`** — where the actual code is today. What ships, what works, what doesn't, what's half-finished, what the binary size is, what the test coverage is. The honest snapshot.

## Reading order

If you've never read this folder before, read in order: `what-we-are` → `what-we-are-not` → `the-five-load-bearing-bets` → `the-current-state`. They build on each other.

If you're coming back to it: jump to whichever one has the question you have. Each is self-contained.
