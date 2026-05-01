# tiny-skia: the commitment, the bills it commits us to

This file is a position paper, not a decision brief. The decision was made before this roadmap was written: carbon-native uses **tiny-skia** as its kernel rasterizer, on the CPU, on every platform, for every workload that isn't explicitly opt-in to the `carbon-canvas` plugin. This file exists because the source material in `carbon-ideas/` was written assuming we'd use Google's full Skia library on the GPU, and the gap between those source docs and reality is wide enough that someone reading them in good faith will reach the wrong conclusions about what carbon-native is. The job here is to lay out the choice, the reasons it was made, what it gives us, and what it costs — clearly enough that nobody re-opens it casually.

If you've already read `00-the-frame/what-we-are-not.md` and the renderer-related sections of `_archive/00-triage-synthesis.md`, the high-level conclusion will be familiar. This file is the long-form.

## What tiny-skia is and what it isn't

tiny-skia is a Rust crate, maintained by Yevhenii Reizner (RazrFalcon). It is a port of selected paths from Google's Skia — specifically the software-rendering paths, the ones that produce pixels using only the CPU. It is not a binding to Skia; it does not compile Skia's C++ code; it does not depend on Skia's build system (GN, Ninja, depot_tools); it does not link in any of Skia's GPU backends (GANESH, GRAPHITE, the historical GL backend); it does not include HarfBuzz, ICU, or FreeType. It is a self-contained pure-Rust crate that takes drawing commands (paths, gradients, images, text glyphs) and produces a `Pixmap` — a flat byte buffer of premultiplied RGBA pixels — by running SIMD-accelerated rasterization code on the CPU.

The crate is roughly 0.7 MB compiled into our kernel. It is heavily optimized (the SIMD paths cover most of the hot inner loops on x86 SSE2/SSSE3 and aarch64 NEON), benchmarks at 200–400 MB/s of fill rate on modern desktop CPUs, and is maturity-pinned in a useful way — Skia upstream changes (GRAPHITE redesigns, font subsystem replacements, color-pipeline overhauls) do not flow into tiny-skia. tiny-skia tracks the slow-moving subset of Skia that is most stable.

What it explicitly does not do:

It does not shape text. You hand it pre-shaped glyph runs (glyph IDs, positions, font references). The shaping — turning a string into a glyph run — is somebody else's problem, and the somebody else in our stack is the work in `text-shaping.md`.

It does not rasterize glyph outlines. You hand it pre-rasterized glyph bitmaps. The rasterization — turning a glyph outline into pixels — is `fontdue` in our stack.

It does not run on the GPU. There is no `wgpu` adapter, no compute shader, no fragment shader. Every pixel it writes is written by CPU instructions executing on the same thread as the rest of the kernel.

It does not handle color management beyond sRGB. ICC profiles, P3 wide-gamut, HDR10 — none of those are tiny-skia's concern. The pixel surface is sRGB; the OS compositor handles whatever scope-out happens after that.

It does not render PDF, SVG-as-a-document-format, or any other higher-level document type. It draws what you tell it to draw.

The narrowness is the point. Skia's C++ codebase is on the order of millions of lines and ships somewhere around 15 MB stripped when bundled into a binary. tiny-skia is hundreds of thousands of lines and contributes around 0.7 MB to ours. The price of the size discount is the things tiny-skia doesn't do — and almost every one of those things is something we've found a smaller alternative for, or something we don't need.

## Why CPU rather than GPU

The instinct, when reading the source material, is to ask: why not GPU? Skia's GPU path is faster on big workloads. wgpu lets us target Metal, D3D12, and Vulkan with one binary. Vello is a Rust-native compute-shader-driven 2D engine that is genuinely impressive and is what the Linebender team would build their own framework around. Iced uses wgpu. Slint can use wgpu. Why are we picking the CPU path?

The honest answer has four parts.

**Driver matrix and operational pain.** A GPU rasterizer means we ship a renderer that has to work on a matrix of (OS) × (GPU vendor) × (driver version) × (driver bug-of-the-week). Chromium maintains a several-thousand-line list of GPU driver bugs they actively work around. Flutter's team has spent multiple person-years on shader compilation jank specifically because the first time a particular shader hits a particular driver, the driver pauses for 1–500 ms while it compiles. macOS Metal is comparatively benign; Windows D3D12 is acceptable; Linux Vulkan is whatever the user's distro and GPU vendor decided to give them. A CPU rasterizer doesn't have any of this. The same code produces the same pixels on every machine that can compile our kernel, full stop.

**Determinism.** We want CI to render apps. We want snapshot tests to compare pixmap A against pixmap B and reliably catch regressions. We want a developer on Windows to produce the same output as a developer on macOS. We want a build server with no display attached and no GPU available to render the app for a smoke test. With a GPU rasterizer, every one of these requires either a software-rendering fallback path (which means we maintain two renderers) or accepting that "the CI render of this UI may not match the developer's render" (which makes snapshot tests near-useless). With CPU, all of these are free. `headless-and-snapshot-tests.md` exists *because* we picked CPU.

**Binary size.** A wgpu-based renderer adds, in our build configuration, around 2.5 MB to the kernel. tiny-skia adds 0.7 MB. The 1.8 MB delta is more than the entire post-extraction kernel-size budget allows for any single subsystem. We could not afford a GPU renderer in the kernel and still ship under 1.5 MB; the math doesn't work. (See `02-binary-size-and-cold-start/extract-wgpu.md` for the math, which moves wgpu to the canvas plugin precisely because it's too big to keep.)

**Workload fit.** GPU rasterization shines on workloads that are fill-rate-bound or path-tessellation-bound — full-screen video, particle systems, complex SVG, dense 60-fps-scrolling rich-content lists. Typical desktop UIs are not those workloads. They are text-bound and layout-bound. A settings page is bottlenecked by laying out the boxes and shaping the words inside them, not by drawing the rectangle that goes behind them. Profile a typical Tauri or Electron app at idle and most frames are 1–3 ms of CPU work plus 0 ms of GPU work; the GPU is idle because there's nothing to do. A CPU rasterizer fits that workload's shape natively, with no operational overhead. The cases where it doesn't fit — the canvas-demo app, the 3d-scene-explorer, video editors of the future — are exactly the cases that should opt into the canvas plugin.

The fifth thing, which the source material handwaves and which is genuinely a real cost: **typical desktop UIs are not all there is**. If you build a paint program, an audio editor with real-time waveform rendering, a complex animated dashboard with 100+ animated layers — those are workloads where a CPU rasterizer is going to feel its limits. The answer for those workloads is `carbon-canvas`. The kernel doesn't pretend to handle them. The kernel pretends to handle the form-heavy, text-heavy, low-animation desktop app, which is most desktop apps.

## What we save by picking CPU

If you compare the source material's renderer chapter (`carbon-ideas/features/performance/04-rendering-and-gpu.md`) phase by phase against what we actually do, the work that disappears is striking.

We delete the entire "tessellation / batching" phase. Path tessellation — turning a vector path into triangles — doesn't exist in our pipeline because we don't draw triangles. We rasterize the path directly into pixels using SIMD-accelerated edge-coverage computation. Lyon, the path tessellator the source material would have us use, is not a dependency.

We delete the entire "command buffer build" phase. We have no command buffer, no GPU API, no per-platform encoder logic. The "submit" phase doesn't exist; "GPU exec" doesn't exist; the per-platform "best GPU API" matrix in `04-rendering-and-gpu.md` is N/A. The 50–80 lines of code our wgpu-using competitors write to handle "pick D3D12 on Windows, Metal on macOS, Vulkan on Linux, fall back to GL on Linux when Vulkan's broken" doesn't exist for us. We have one path. It is the same path on every OS.

We delete shader compilation entirely. There are no shaders. The "shader compilation and PSO caching" section of the source material is N/A. The `~/.cache/carbon/skia-pso/` directory the source material wants us to ship doesn't exist. The first-paint stutter the source material warns about doesn't exist. Frame N + 1 is the same speed as frame 1 because there's no JIT-compiled code path that hasn't yet been hit.

We delete GPU device-loss recovery. The "VK_ERROR_DEVICE_LOST" handling code path the bad-practises doc (`bad practises/03-webview-and-native-rendering.md§7`) demands we write, doesn't exist. The "recreate the swap chain" logic, the "fall back to software when the driver crashes" logic, the "test by disabling the GPU mid-run" logic — all N/A. CPU rasterization has no device to lose.

We delete the entire color-management chapter as a v1 concern. The source material's ICC-profile-handling, P3-opt-in, scRGB-extended-range, float16-buffer machinery is mostly applicable only on a GPU pipeline that can shader its way through gamut conversions cheaply. On CPU, we render to sRGB, hand the OS sRGB pixels, the OS does whatever its compositor does. P3 and HDR are deferred indefinitely.

We delete vsync as a complicated topic. The source material's FIFO vs MAILBOX vs IMMEDIATE vs FIFO_RELAXED matrix doesn't quite apply — we are not running a swap chain in the GPU sense. `softbuffer` presents a CPU-mapped buffer; the OS compositor's vsync does what it does. Frame pacing is "produce a frame, hand it to softbuffer, sleep until the next display tick," and the next display tick is whatever the OS reports. This is *easier*, not harder, than getting GPU swap-chain modes right.

We delete shader validation, GPU-side `printf` extensions, validation layers in CI, and Metal validation environment variables. None of that is in our world.

The collective effect: the operational surface of our renderer is dramatically smaller than a GPU competitor's. The piece of software a developer at carbon-native is on call for, on a Saturday, is dramatically smaller. The bug class "this works for me but not for the user" gets dramatically smaller — the failure modes that remain are mostly "we shipped a rendering bug, the bug reproduces everywhere, we fix it in one place."

The bug class "we shipped a working app and the user's machine was different from our CI" mostly disappears.

## What we accept by picking CPU

The bills are real and worth being clear about.

**Lower peak fill rate.** A GPU can fill a 4K screen with a single textured quad in roughly 0.1 ms. tiny-skia takes longer. The exact number depends on what's being filled — a flat color is faster than a gradient; a gradient is faster than a textured composite; an antialiased path is more expensive than any of the above. Order of magnitude: tiny-skia at 200 MB/s on a 2880×1800 display is around 30 MP/frame at 60 Hz, which is the budget for one full-screen repaint per frame at that resolution. At 4K and 144 Hz we'd be over budget for full-screen repaints. The way out is `damage-tracking.md` — almost no real frame needs to repaint the whole screen, and once we only repaint the dirty rectangle, the fill-rate concern dissolves.

**Higher CPU cost on busy frames.** On a frame where everything is changing — a complex animated dashboard, a scrolling rich-content list, a mid-resize repaint — we burn CPU where a GPU competitor would burn GPU. The CPU cost matters more on a battery-constrained laptop than the GPU cost would, because integrated GPUs draw less power for the same work and dedicated GPUs are usually idle anyway. The mitigation: damage tracking, again. The fallback: tell the developer to opt into `carbon-canvas` for the animation-heavy workloads where the trade-off doesn't favor CPU.

**The text-shaping bill.** A GPU+Skia stack inherits HarfBuzz from Skia's bundle. We don't. We have to ship our own shaping pipeline (`text-shaping.md`), which is roughly 25–35% of the engineering work in this epic and a multi-MB binary cost depending on how much Unicode coverage we want. This is the largest single hidden cost of the choice. If you compared our binary, post-shaping-bill-paid, against a Slint or Iced binary that includes shaping, we're competitive. But the bill has to be paid.

**No effects pipeline.** Real-time blur (Gaussian, frosted-glass), color matrix filters (sepia, hue rotation), displacement maps, complex blend modes beyond what tiny-skia supports — these are GPU-shader workloads. We don't have them. We have what tiny-skia gives us: the basic Porter-Duff blend modes, simple linear and radial gradients, and image compositing. Apps that need fancy effects use the canvas plugin. v1 doesn't pretend otherwise.

**No accelerated image scaling for video.** A GPU can decode and scale a 4K video frame for free; we cannot. A video-playback feature in carbon-native, if we ever wanted one, would belong in a plugin that decodes to a texture and presents through the canvas plugin's wgpu surface. Not a v1 concern.

**No subpixel AA on display.** tiny-skia does grayscale antialiasing for text. The source material's "LCD subpixel AA when DPI ≤ 1.5" recommendation doesn't apply — tiny-skia doesn't have an LCD path. On a 1× display, our text is slightly less crisp than a Skia-on-GPU app's would be at the same size. On the 2× and higher displays that have been the norm since 2016, this doesn't matter. The few users on 1× 1080p displays will notice if they look closely; most will not.

## How this compares to other Rust UI frameworks

For calibration, the Rust UI ecosystem has converged on a few rendering patterns. Where each one sits relative to ours:

**Slint** uses its own software rasterizer for the embedded path and `femtovg` (wgpu-based) for the desktop path. Slint's binary, in its smallest configuration, can come in under 1 MB. They make slightly different trade-offs (their authoring DSL is custom, not JSX) but the rendering shape — software for the constrained case, GPU for the rich case — is something we share with them, just with the boundary in a different place. They keep both renderers in their kernel; we keep only the software one and put the GPU one in a plugin.

**Iced** uses wgpu by default, with `tiny-skia` as a software-rendering fallback. Iced is roughly 5–8 MB depending on configuration. They went GPU-first; we went CPU-first. Their binary is bigger; their default fill rate is higher; their snapshot-test story requires the software path, which is exactly tiny-skia. The interesting thing: Iced demonstrates that tiny-skia can carry a real desktop UI; their software fallback isn't a toy.

**Druid / Linebender** have moved over time from `piet-cairo`/`piet-direct2d` (per-platform native APIs) to `vello` (their own GPU compute-shader engine). Vello is impressive, the binary cost is in the multi-MB range, and the workloads it targets (Linebender's own runebender font editor, complex 2D-graphics-heavy apps) are not our typical workloads. Vello is the GPU competitor we're explicitly not picking. If we ever did, it would mean accepting wgpu in the kernel, which means accepting 2+ MB of kernel growth, which means giving up the size differentiation. Not worth it for v1.

**egui** is immediate-mode and CPU-renders by default. Its niche is dev tools and game UIs; it is not a fit for production desktop apps because of the immediate-mode redraw-everything-every-frame model. Our scene-graph-with-damage-tracking approach is the production-grade analog of what egui does for tooling.

**Flutter** uses Skia (now Impeller) on GPU, ships in the 20+ MB range, and has the operational pain of a multi-platform GPU pipeline. Flutter is the existence proof that you can ship a real cross-platform UI on Skia, but the binary cost makes it a poor fit for our 1.5 MB target.

The Rust desktop UI space has, broadly, decided that `wgpu` is the future and that the binary cost is acceptable. We're the outlier that says: for the desktop-app-sized workload at the desktop-app-sized binary budget, CPU is the right answer.

## What this commits us to operationally

A few things follow from "the kernel renderer is CPU-only" that aren't explicit decisions but are immediate consequences.

We need first-class headless rendering. Free, given the choice (`headless-and-snapshot-tests.md`).

We need damage tracking, urgently. P0 work (`damage-tracking.md`). Without it, idle CPU is unacceptable on battery.

We need real text shaping before v1. Multi-MB bill (`text-shaping.md`). Without it, we cannot ship to Asia or to the Middle East.

We need an opt-in GPU escape hatch. Already in plan via `carbon-canvas` (`canvas-plugin-and-wgpu.md`, plus `02-binary-size-and-cold-start/extract-wgpu.md`).

We need a snapshot-test infrastructure that exploits determinism. Free, given the choice; explicit work in `headless-and-snapshot-tests.md`.

We need accessibility from day one. AccessKit is the answer; the open call is whether kernel or required-plugin (`accesskit-strategy.md`).

These all flow downstream from "we picked tiny-skia." None of them is in conflict with the choice; they are the choice's natural consequences.

## What would change our minds

The way this commitment gets revisited honestly:

If, at v1.0, real apps consistently can't hit 60 Hz on the median 2020-laptop in steady state — not at idle, but during routine interaction — and damage tracking has been done and isn't enough, we have a problem. The fix is probably not "switch to GPU"; it's probably "make tiny-skia faster" or "find a particular hot path and offload it." But if every plausible fix has been tried and the budget is still over, the discussion of "ship `wgpu` in the kernel as an opt-in renderer" becomes legitimate. We don't expect to land there.

If real apps consistently demand effects beyond what tiny-skia can do — real-time blur on every frame, complex color filters as part of standard UI chrome — and the developer pattern of "use `carbon-canvas` for that" turns out not to fit the workflow, we have a different problem. The fix is probably tooling around the canvas plugin, not the kernel renderer.

Neither outcome is likely on current evidence. tiny-skia is being used, in production, by enough projects (its dependents on crates.io are a long list) that "is the rasterizer good enough" is mostly answered by their existence.

## Open sub-questions

1. **Do we ever upstream improvements to tiny-skia?** If we find a hot path that benefits from additional SIMD work or a missing primitive, do we send patches upstream or maintain a fork? The right answer is upstream where possible, fork for kernel-specific concerns. We don't have a hot path that demands either today.

2. **What is the mid-term maintenance story if RazrFalcon stops maintaining tiny-skia?** The crate is well-architected and its surface is small; forking is feasible. The fork would not be a multi-person-year project, the way forking Skia would be.

3. **Could we use `tiny-skia` directly from JS at some point?** The current paint API is internal to the kernel. Exposing it via `<Canvas>` or a similar JSX intrinsic, but for 2D only (not 3D, not GPU), would be a "carbon-canvas-2d" alternative to the wgpu-based plugin. That would be smaller and CPU-only. Probably worth considering once `carbon-canvas` v1 has real users.

4. **Subpixel layout?** tiny-skia draws at integer pixel boundaries by default, with antialiasing for sub-pixel coverage. Some apps want explicit subpixel positioning of text (sub-DIP precision). Not v1.

These are notes; none is a v1 blocker.
