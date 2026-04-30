# 07 — Renderer

The renderer is what the user actually sees when they run a carbon-native app. Every other epic is, from the user's point of view, plumbing in service of this one. If the renderer paints the wrong pixels, paints them too slowly, paints them inconsistently across machines, fails to render Korean text, or fails to expose anything to a screen reader, none of the other epics' wins matter. Conversely, when the renderer is right — fast, correct on every script, deterministic across CI runs, accessible by default — the rest of the framework's discipline becomes legible to the user as "this app feels good."

This epic is the part of the roadmap most likely to be misread, because most of the source material in `carbon-ideas/` was written by someone who assumed we use Skia. We don't. The renderer is **tiny-skia** — a pure-Rust software port of the rasterization paths from Google's Skia, CPU-only, no GPU backend, no GANESH, no GRAPHITE, no Vulkan, no Metal, no D3D12, no shader compile, no driver matrix, no device-loss recovery. If you read `carbon-ideas/features/architecture/05-rendering-and-gpu.md` or `carbon-ideas/features/performance/04-rendering-and-gpu.md` and your model of carbon-native is "Skia plus wgpu plus Impeller," the rest of this epic will read like contradictions. They aren't contradictions; they're the working out of the actual choice. The two source docs were written under a different premise that never landed.

## What the renderer is, concretely

The renderer in carbon-native is a stack of five pieces, all of them in the kernel binary `carbon-mini.exe`:

`tao` opens an OS window and gives us an event loop. `softbuffer` gives us a presentable pixel surface attached to that window — the surface we hand the OS for compositing. `tiny-skia` rasterizes paths, gradients, text, and images into that pixel surface using only the CPU. `fontdue` rasterizes individual glyph outlines into the small bitmaps that `tiny-skia` blits as text. `Taffy` computes layout — sizes and positions of the boxes the renderer then paints into.

That stack is the whole kernel-side renderer. There is no GPU pipeline. There is no shader. There is no swap chain (in the GPU sense — `softbuffer` does present an OS surface, but it's a CPU-mapped pixel buffer, not a GRAPHITE-style flip-model swap chain). There is no command buffer. The phrase "frame budget" still applies, but it decomposes into reactive update + layout + paint, not the eight-phase Skia-on-GPU breakdown the source material's `04-rendering-and-gpu.md` lays out. Most of that file's "deep dive" sections (Vulkan vs D3D12 vs Metal, persistent mapped buffers vs staging, FIFO_RELAXED vs MAILBOX swap-chain modes, shader pipeline-state-object caching, GPU TDR recovery, NVIDIA driver-side optimization) are about a renderer we don't have. They are not relevant to the carbon-native renderer.

What we do have — and what the rest of this epic is about — is a CPU rasterizer, plus the bills that come with it.

## What committing to tiny-skia commits us to

A CPU rasterizer is simpler than a GPU one in many ways and harder in a few specific ones. The simpler ways are summarised in `tiny-skia-commitment.md`: deterministic output (the same JSX produces the same pixels on every machine, in CI, in headless mode, on a developer's laptop, on a build server with no display), no shader compile jank, no driver matrix to test against, no first-frame compilation stutter, no device-loss recovery code path, no "this app paints fine on Intel iGPU but crashes on AMD discrete" bug class. Free determinism is the load-bearing operational property. It's why the snapshot-test story in `headless-and-snapshot-tests.md` works at all.

The harder ways come in three buckets, each of which has its own file in this epic.

The first hard part is **text shaping**. Browsers and Skia-on-GPU stacks come bundled with HarfBuzz (text shaping), ICU (bidirectional text, segmentation, normalization), and FreeType or DirectWrite or CoreText (glyph rasterization). Together those handle the part of the world's text that doesn't fit a 1980s assumption of left-to-right, single-script, monospaced ASCII. That part is roughly 25% of potential users — anyone typing Chinese, Japanese, Korean, Arabic, Hebrew, Persian, Hindi, Bengali, Thai, Vietnamese, or any combination thereof. We don't get HarfBuzz for free. `fontdue` rasterizes glyph outlines but does not shape; it has no notion of an Arabic ligature cluster or a Devanagari conjunct. If we ship v1 with `fontdue` alone and no shaping pipeline, we have shipped a framework that cannot render most of the world's writing systems correctly. `text-shaping.md` is the brief for the work that fixes this. It is the single largest hidden engineering bill in the entire roadmap.

The second hard part is **damage tracking**. A CPU rasterizer has, in absolute terms, lower fill rate than a GPU one. `tiny-skia` is heavily SIMD-optimized internally and benchmarks at 200–400 MB/s on modern x86, which is enough for a 2880×1800 surface at 60 Hz with margin. It is not enough to repaint that surface every frame at 144 Hz with margin, especially on a battery-constrained laptop. The way out is not to make the rasterizer faster; it's to do less rasterization. The window-level damage skip ("if no signal changed, paint nothing, sleep until input or vsync") collapses idle frames from ~5 ms of work to 0 ms of work, which is a 20–40% laptop-battery improvement on a UI that's mostly idle (which is most UIs most of the time). The subtree-level damage tracking ("only repaint the rectangle inside the changed component's bounds") collapses busy frames by another order of magnitude. The cached-pixmap LRU ("a static settings panel was painted three frames ago; reuse the pixmap") is the third tier. `damage-tracking.md` is the brief; this is P0 work.

The third hard part is **accessibility**. A CPU pixmap has no semantics. The OS accessibility APIs (UIAutomation on Windows, NSAccessibility on macOS, AT-SPI on Linux) need a parallel tree of roles, names, and bounds, kept in sync with the painted UI, exposed through `accesskit_winit` / `accesskit_macos` / `accesskit_unix`. AccessKit itself is around 150–300 KB of binary. For enterprise procurement (Section 508, EN 301 549) and many app-store policies, accessibility is mandatory. Retrofitting it after v1 is a known graveyard — the people who tried (Slint, early Iced, early Druid) all describe it as one of the hardest pieces of work in their projects. `accesskit-strategy.md` is the **CHOICE** file for whether AccessKit lives in the kernel (eats into the 1.5 MB budget) or as a required plugin (`carbon-a11y` mandatory in every app's `carbon.toml`) or is deferred (which the framing doc effectively forbids, but is on the list for completeness).

## What's in this epic

The files, in roughly the order you should read them:

`tiny-skia-commitment.md` is the position paper. It explains why CPU rasterization is the right choice for a desktop UI framework that values size discipline and determinism over peak fill rate. It enumerates the bills the choice creates. It cites tiny-skia, Slint, Iced, Druid, Linebender's Vello (as the GPU alternative we're explicitly not picking), and the source-material proposals that assumed Skia.

`damage-tracking.md` is the feature brief for the most leveraged perf work in the entire framework. Window-level damage skip is a small change that produces a large win. Subtree-level damage tracking is a moderate change with a moderate win. Cached-pixmap LRU is the largest change with the most situational win. The file lays out all three and how they interact with the reactive system.

`text-shaping.md` is the feature brief for the largest hidden bill. It lays out what shaping actually is, why `fontdue` alone doesn't suffice, what `rustybuzz` plus `cosmic-text` (or `parley`) plus `icu_bidi` plus per-script font fallback adds in binary cost (probably multi-MB), and how that interacts with the size budget. It surveys the alternatives (platform-native shaping, OS font-fallback APIs, `swash`, the Linebender stack) and the open questions about which Rust crates are mature enough to commit to.

`accesskit-strategy.md` is the **CHOICE** file. AccessKit in kernel, AccessKit as required plugin, or AccessKit deferred — each with its bills and benefits.

`glyph-cache-and-fonts.md` is the feature brief for the small but real wins in the text rasterization path. Pre-rasterize ASCII at body sizes during init. Per-(font, size) glyph slabs. The bundled-font subset story.

`canvas-plugin-and-wgpu.md` is the feature brief for the escape hatch. Apps that genuinely need GPU work (3D scenes, video filters, particle systems) opt into the `carbon-canvas` plugin, which owns wgpu. The kernel knows about the `<Canvas>` JSX intrinsic; the plugin owns the pipeline. This file cross-references `02-binary-size-and-cold-start/extract-wgpu.md`.

`headless-and-snapshot-tests.md` is the feature brief for the property that falls out of CPU rasterization for free. `OffscreenWindow`, SSIM golden-bank tests, deterministic CI, no display required.

## Where this epic doesn't go

A few things that live in adjacent epics and should not be re-litigated here.

The choice of layout engine is `Taffy`, settled. `carbon-ideas/features/architecture/07-layout.md` has the full decision matrix and picks Taffy over Yoga, Stretch, Cassowary, and "write our own." Nothing in this epic is going to revisit that. The Taffy integration is a paint-time concern only insofar as paint reads the laid-out boxes Taffy produced; the layout work itself is in `08-framework-layer/` (the reactivity-to-layout binding) and `16-performance-baselines/` (the layout-pass profiling).

The reactive system is Solid (or possibly its successor; that's the open call in `08-framework-layer/`). The renderer is downstream of reactivity — when a signal changes, the framework decides what subtrees need re-paint, marks the affected dirty rects, and the renderer does the work. The renderer doesn't know about signals; it knows about dirty rects.

The bundle-loading and bytecode story is `05-build-pipeline/`, not here.

The GPU plugin (`carbon-canvas`) is the one place a GPU pipeline exists in carbon-native, and the binary-size extraction is `02-binary-size-and-cold-start/extract-wgpu.md`. This epic only deals with the kernel-side handoff (the `<Canvas>` JSX intrinsic and how the kernel composites the plugin's output into the tiny-skia surface). Everything else is in the canvas plugin's own crate.

## What v1.0 success looks like for this epic

A v1.0 carbon-native app paints correctly on every script we test (English, Chinese, Japanese, Korean, Arabic, Hebrew, Hindi, Thai, plus mixed-direction lines containing two or more of these). It paints correctly at every DPI we test (100%, 125%, 150%, 200%, mixed-DPI multi-monitor). It exposes a complete accessibility tree to NVDA, VoiceOver, and Orca. It hits 60 Hz on the median 2020-laptop on the test corpus (settings page, 1k-row table, infinite-scroll feed, animated dashboard). It paints zero work per frame when the UI is idle. It produces deterministic pixmaps in CI for snapshot tests. It does all of this without using a GPU.

That is a substantial set of commitments. None of them is novel — every one of them has been done before by some framework. The novelty is doing all of them in a 1.5 MB kernel that doesn't ship Skia.

## Status snapshot

The kernel renderer works. `kitchen` and the demo apps paint, with `fontdue` doing glyph rasterization and `tiny-skia` doing the compositing. Latin text renders correctly. Per-frame work is unmeasured (Tracy zones land in `02-binary-size-and-cold-start/tracy-instrumentation.md`). Damage tracking does not exist; every frame currently re-paints the whole window. Text shaping does not exist; CJK and RTL are broken. AccessKit is not wired in; screen readers see nothing. Snapshot tests do not exist.

The honest summary: the renderer paints, but most of the bills above are unpaid. v1.0 is the version where they're paid.

## Open sub-questions

These are the questions that don't fit cleanly into any one of this epic's files but affect more than one of them:

1. **Does the kernel ever do non-text vector path rendering at scale?** SVG paths, complex gradients, blurred shadows. These are CPU-cheap in `tiny-skia` for small inputs and CPU-expensive for large ones. We haven't profiled either. If a real app shows up needing thousands of long paths, the answer might be "ship a `tessellate()` helper that pre-flattens paths," might be "tell the developer to use `<Canvas>`," might be "accept it." We won't know until we measure.

2. **What is the policy on emoji?** Color emoji is its own font format (Apple's color font, Google's COLR/CPAL), needs separate rasterization, is a multi-MB asset commitment if bundled. Do we bundle Noto Color Emoji (~10 MB)? Use the OS font when available (per-platform fallback)? Render text-only and skip emoji? `text-shaping.md` raises this; the answer is open.

3. **Do we ever target HDR / wide-gamut?** P3 surfaces on macOS Apple Silicon. HDR10 on Windows. Both add color-management code, both add cost. The current answer is sRGB only, with the door open. Probably stays that way through v1.

4. **What is the scrolling story?** Infinite-scroll lists with cached subtree pixmaps are the natural fit for `damage-tracking.md`'s third tier, but the eviction policy and the scroll-velocity-aware re-paint cadence are unsolved. Probably ship in v1.1 once we have real apps.

These are not v1 blockers. They are noted so we don't pretend the renderer story is closed when it isn't.
