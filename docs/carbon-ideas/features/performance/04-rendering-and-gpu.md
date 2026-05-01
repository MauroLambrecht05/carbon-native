# 04 — Rendering and GPU

## What a frame actually is

A frame consists of these phases, in order:

1. **Reactive update.** Solid/Char effects fire; new state is committed.
2. **Layout.** Taffy walks the tree; sizes and positions are computed.
3. **Recording.** The renderer turns the laid-out tree into a sequence
   of GPU-bound commands (a Skia `SkPicture` or equivalent).
4. **Tessellation / batching.** Paths become triangles; draw calls are
   merged where possible.
5. **Command buffer build.** Commands are encoded for the GPU API
   (Vulkan/Metal/D3D12/GL).
6. **Submit.** Buffer handed to the driver; queued for the GPU.
7. **GPU execution.** Vertex shaders → rasterization → fragment shaders
   → blend → write to swap-chain image.
8. **Present.** Swap-chain image flipped to the screen at the next
   vsync (or sooner with MAILBOX / VRR).

At 60Hz the budget is 16.6ms; at 120Hz, 8.3ms; at ProMotion 120Hz, the
panel can do anywhere from 24Hz to 120Hz adaptively.

A breakdown for a moderately complex Carbon app frame on a 2022 laptop:

| Phase | Typical (ms) | Notes |
|---|---|---|
| Reactive update | 0.1 – 2 | Solid is fast; Char should match |
| Layout | 0.2 – 4 | Taffy on 1k nodes ≈ 1ms |
| Recording | 0.3 – 3 | dominated by text and gradients |
| Tessellation | 0.5 – 4 | Skia on CPU; Vello on GPU compute |
| Command buffer build | 0.3 – 1 | per-API overhead |
| Submit | 0.05 – 0.5 | one syscall |
| GPU exec | 1 – 10 | dominant for complex pages |
| Present + vsync | 0 – 16 | wait for vsync if FIFO |

Most apps spend the most time in **recording + GPU exec**. Reducing
either is the highest-leverage frame-time win.

## Skia: what it is, what it does

Skia is the 2D rasterization library Google built for Chrome,
Android, Flutter, and Firefox-on-Android. It accepts canvas-style 2D
drawing commands (paths, gradients, text, images, blend modes, masks,
filters) and produces pixels via one of several backends:

- **GL** (OpenGL ES 3 or desktop GL): mature, portable, leaky abstraction
- **Vulkan**: low-overhead, explicit, supported on Linux/Android/Windows
- **Metal**: macOS/iOS first-class
- **Direct3D 12**: Windows, gaining adoption (Chrome uses it now)
- **CPU** (raster): software fallback; useful for headless tests

Skia internally:

- Maintains a **GrContext** (or its successor `GrDirectContext`),
  a per-window GPU state object.
- Uses an **SkSurface** for each render target (window backbuffer,
  offscreen buffer for caching).
- Records via `SkCanvas` — either directly to a surface, or to an
  `SkPicture` for replay.
- Tessellates paths on the GPU (since Ganesh/Graphite work; older
  Skia did much of this on CPU).
- Caches glyph rasterizations in an **atlas** texture, keyed by glyph
  ID + size + subpixel offset.
- Caches **MSDF** (multi-channel signed distance field) glyphs for
  scalable text in newer Skia.

Skia is large (~15MB stripped for a binary including it). It is,
however, the most battle-tested 2D engine on earth.

## Skia vs Vello vs Impeller — the live shootout

| | **Skia (Ganesh)** | **Skia (Graphite)** | **Vello** | **Impeller** |
|---|---|---|---|---|
| Origin | Google, ~2008 | Google, 2022 | Linebender (Raph Levien), 2021 | Apple/Flutter, 2022 |
| Approach | GPU-accelerated 2D, mostly fragment | redesigned Skia for explicit-API GPUs | Compute-shader-driven 2D | precompiled shaders, no JIT compile |
| Languages | C++, used from Rust via `skia-safe` | C++ | Rust | C++ |
| Backend | GL/Vk/Mtl/D3D12 | Vk/Mtl/D3D12 | wgpu (so all of them) | Mtl/Vk |
| Binary size | ~15MB | similar | ~3MB | ~5MB |
| Strengths | mature; covers every 2D need | better on modern GPUs | smallest, GPU-compute first | no shader compile jank |
| Weaknesses | large; some shader compile jank | newer, less mature | text/effects gaps; less complete | Flutter-flavoured |
| State | production-ready | ready for production trial | usable, gaps | production in Flutter |
| Verdict | safe baseline | next stop after Skia/Ganesh | watch closely; consider 2026+ | not for Carbon |

**Recommendation:** Stay on Skia (Ganesh today, Graphite when stable)
for v1. Vello is real and exciting but has gaps in text rendering,
blend modes, image filters, and effects. Re-evaluate in 12 months.

The bet that pays off here is **building the renderer abstraction
thinly enough that you can swap.** A `Renderer` trait with `record(&mut
self, picture: &Picture)`, `present(&mut self)`, and a small surface
of primitives could span Skia and Vello. Don't expose `SkCanvas` to
DSL user code.

## Backend selection on each platform

| OS | Best | Fallback | Notes |
|---|---|---|---|
| Windows 10+ | D3D12 | D3D11 → GL | D3D12 is now the Chrome default |
| macOS | Metal | (no fallback) | Metal everywhere; OpenGL is deprecated |
| Linux | Vulkan | GL | Vulkan on Mesa/Nouveau is good; native NVIDIA Vulkan is great |
| Android | Vulkan | GLES3 | Vulkan on most devices since 2020 |
| iOS | Metal | (no fallback) | |

Skia auto-selects, but lets you pin. **Pin and persist** — see startup
chapter.

## The command queue, command buffer, and submission

A modern GPU API exposes:

- A **device** (the GPU as software handle)
- One or more **queues** (graphics, compute, transfer)
- **Command buffers** — recorded sequences of draw/dispatch/copy ops
- A **swap chain** — a small cycle of images presented to the display

Recording a command buffer is CPU-side; it's a serialization of the
ops. Submission hands the buffer to the driver, which reorders and
dispatches it to the GPU. The GPU executes asynchronously.

Two subtleties:

- **CPU-GPU synchronization.** If the CPU writes to a buffer the GPU
  is reading, you need a barrier or you get torn data. Fences,
  semaphores, and resource tracking handle this. Skia hides it; Vello
  via wgpu hides it too.
- **CPU-GPU pipelining.** With triple buffering you can be recording
  frame N+2, the driver is queueing N+1, and the GPU is executing N.
  CPU and GPU run in parallel. Lose one of these and you serialize.

Carbon's render path should:

1. **Record on the UI thread (or a dedicated record thread).**
2. **Submit on the engine thread,** never the UI thread.
3. **Maintain at least 2 in-flight frames** for CPU-GPU overlap.

## Persistent mapped buffers and staging

When CPU updates data the GPU needs to read (vertex buffers, uniform
buffers, dynamic textures), there are three patterns:

1. **Allocate-write-discard.** One buffer per frame; GPU copies it.
   Simple; allocation churn.
2. **Persistent mapped + ring**. One large buffer, mapped permanently.
   CPU writes to a ring section; GPU reads from another. Pointers
   advance per frame. Zero copies, but synchronization required.
3. **Staging buffers.** CPU writes to host-visible staging; transfer
   queue copies to device-local. Best GPU bandwidth on discrete GPUs;
   one extra copy.

Skia handles this internally; you don't get to choose. Vello via wgpu
exposes it. If Carbon ever writes its own GPU code (custom
post-processing, shadow rendering), use option 2 for per-frame data
and option 3 for persistent assets.

On Apple Silicon's unified memory, **all of this is moot** — there is
no host-vs-device memory distinction. Persistent mapped is essentially
free. Take advantage.

## Glyph cache and atlas packing

Text is the most expensive 2D primitive. Each rendered glyph is, in
order:

1. **Shape** (HarfBuzz/CoreText): convert text+font+features into a
   glyph run.
2. **Rasterize** (FreeType/CoreText/DirectWrite): convert glyph
   outlines + size + subpixel offset into pixels.
3. **Pack into atlas**: place the bitmap in a shared GPU texture
   (`GrAtlasTextOp` or equivalent).
4. **Draw quad**: per glyph, one textured quad referencing the atlas.

The atlas is keyed by `(font, glyph_id, size, subpixel_offset)`. Cache
hit: a quad reference. Cache miss: a 0.05–0.5ms rasterization per
glyph.

Skia handles all of this. Tuning levers:

- **Atlas size.** Default is per-font 2048x2048 RGBA. Bumping to
  4096×4096 reduces evictions on text-heavy apps; costs 64MB GPU.
- **MSDF**: scalable; one atlas entry per glyph regardless of
  size. Saves memory at the cost of some quality at small sizes.
  Modern Skia supports this; check your build flags.
- **Pre-warming**: at startup, render the alphabet at the body size
  into the atlas. First-paragraph render is then atlas-hot.

For Carbon: pre-warm the system font at typical body sizes during
init. Worth ~5–20ms on first paragraph.

## Path tessellation

Vector paths (rectangles, circles, arbitrary curves) become triangles
the GPU can rasterize. Two strategies:

1. **CPU tessellation** (Skia historically): walk the path, output
   triangles. Stalls the CPU; cache-friendly for small paths.
2. **Stencil-and-cover**: draw the path as a fan of triangles; use the
   stencil buffer to mask coverage; cover with a quad. GPU-friendly;
   uses stencil bandwidth.
3. **GPU compute tessellation** (Vello, Skia Graphite): a compute
   shader does the work. Best on modern GPUs; requires compute support.

For Carbon: rectangles, rounded rectangles, and circles are 95% of
real-world paint. Skia recognizes these as fast paths. Long, complex
SVG paths are the rarer expensive case.

## Damage tracking — only redraw what changed

Most of a desktop app's UI is static frame-to-frame. Re-rendering the
whole window when only one line of text changed is a 10–50× waste.

Levels of damage tracking:

1. **None.** Redraw everything every frame. Many compositors expect
   this; it's wasteful on desktops.
2. **Window-level dirty.** If nothing changed, skip the frame
   entirely. Trivial to add; saves enormous power on idle UIs.
3. **Subtree-level dirty.** Sub-windows / panels track invalidation;
   frames recompose only changed regions, copying the rest from the
   previous frame.
4. **Op-level dirty.** Each draw op tracks its bounds and dirty state.
   The frame is reconstructed from a mix of cached pictures and
   fresh ops.

Skia supports all of this via `SkPicture` and offscreen surfaces. The
DSL roadmap (`02-rendering-and-draw.md` E.1) calls for static-region
pre-flattening, which is the same machinery.

**Carbon should implement at least levels 2 and 3.** Level 4 is the
roadmap's compile-time scene-graph optimizer territory.

The biggest single win — **don't render frames when nothing changed**
— is small in code (a hash of the reactive state, skip if unchanged)
and large in user-perceived smoothness (no battery drain on idle).

## Triple buffering, swap-chain modes, vsync

Swap-chain modes:

- **FIFO** / V-Sync on. Present queues; if app is faster than display,
  it blocks. Steady, no tearing, latency = 1 frame minimum.
- **MAILBOX** / triple buffer. App always presents; queue holds at
  most one image; new arrivals replace it. No tearing, low latency,
  GPU may do work that's discarded.
- **IMMEDIATE** / V-Sync off. Always present, allow tearing. Lowest
  latency for benchmarks; bad for users.
- **FIFO_RELAXED** / Adaptive. FIFO when on time, IMMEDIATE when
  late. Used by FreeSync.

For desktop apps:

- **Default to FIFO.** Smooth, no tearing, predictable.
- **Offer MAILBOX** for "performance mode" or for displays with VRR.
- **Never IMMEDIATE** in shipped products.

VRR (FreeSync, G-Sync, ProMotion) lets the display refresh at any rate
within a range. The pixel target is to **render at the display's
current refresh rate, smoothly**. ProMotion adapts dynamically; an
app that varies frame time wildly will see the display lock to the
slowest mode. Maintain consistent frame time even when you could go
faster.

## Shader compilation and PSO caching

The first time a GPU pipeline is used, the driver compiles its
shaders. This can take 1–500ms depending on shader complexity and
driver. **This is the dominant source of "first interaction stutter"
in modern games and apps.**

Mitigations:

1. **Pre-compile pipelines at build time** using the platform's
   pre-compile API:
   - Vulkan: `VK_KHR_pipeline_executable_properties` and
     pipeline cache files.
   - D3D12: `ID3D12Device::CreatePipelineLibrary`.
   - Metal: `MTLBinaryArchive`.
2. **Cache compiled pipelines on disk** keyed by GPU + driver version.
   First run pays; second run instant.
3. **Pre-warm at startup** by issuing dummy draws of every shader
   variant before showing the UI.

Skia internally has a `GrPersistentCache` interface for this. Wire it
to a file in `~/.cache/carbon/skia-pso/`. Effort: S; payoff:
significant on second-run cold start, especially Windows D3D12.

## GPU driver hazards

### Windows: Timeout Detection and Recovery (TDR)

If a GPU command takes more than 2 seconds (default), Windows resets
the GPU. The app's GrContext is gone; Skia surfaces are invalid; the
window is black until rebuilt.

This happens to apps that submit huge command buffers (typically a bug
during long-running async work). For Carbon: chunk command buffer
sizes; never submit a single buffer that could take >100ms.

### macOS: Metal validation

Debug builds enable Metal validation, which catches API misuse but
costs 30–80% performance. **Disable in release builds.** Set
`MTL_DEBUG_LAYER=0` in env or build with `MTL_DEBUG_LAYER=NO` in
Info.plist.

### NVIDIA driver-side optimizations

The NVIDIA driver does aggressive shader and command buffer optimization
in a background thread. The first run after a driver update can be
slow; subsequent runs see compiled-and-cached shaders. Don't fight it.

## Color spaces and HDR

Most apps work in sRGB. Modern displays and OS APIs increasingly
support:

- **P3** (DCI-P3): wider gamut. macOS default since 2017.
- **Rec. 2020 / HDR10**: HDR. Movies, games.

Performance implications:

- **Wider gamut surfaces** (P3) are usually the same backing format
  as sRGB but with a different color profile. Free.
- **Float16 surfaces** (HDR10 path) double bandwidth. Frame budget
  can suffer if the GPU was bandwidth-bound.
- **Color management** (matrix transforms in shaders) costs ~0.5ms
  per full-screen pass. Negligible unless every frame does
  it.

For Carbon: sRGB by default, P3 on macOS where the native surface
already is, HDR opt-in via a window flag.

## Variable refresh rate / adaptive frame budget

A 120Hz display with VRR can present at any rate from ~24 to 120Hz.
The right strategy:

1. Measure actual frame time (record start, present time).
2. Predict next frame's budget.
3. If you have headroom, do extra (animation polish).
4. If you don't, drop the lowest-priority work (decorative effects,
   not content).

Carbon's scheduler should expose `frame_budget_ns()` to draw blocks
and effects. The DSL can have a `priority` decorator on effects:
priority high runs always, priority low only with budget.

## Headless rendering

For tests, snapshot validation, server-side rendering of cards:

- Skia: `SkSurface::MakeRasterN32Premul(w, h)` — pure CPU. No GPU
  needed.
- Vello: `wgpu` headless adapter.

Useful for:

- Visual regression tests (write a `.png`, compare against a baseline).
- Pre-render thumbnails for app lists.
- Generate icons/cards on a build server with no GPU.

Effort: trivial; should be a feature flag from day one.

## Carbon-specific: the `draw {}` lowering

Per the roadmap (02 A/B/C/E), `draw {}` blocks should:

1. Lower at Babel time to a sequence of typed Skia ops.
2. Partition into static (no signal reads) and dynamic regions.
3. Static regions become `SkPicture`s recorded once at component
   instantiation.
4. Dynamic regions re-record per signal change, batched per frame.
5. The composed picture per frame is a list of `(picture, transform)`
   pairs — Skia replays this efficiently.

Hit-testing via R-tree per `draw` block: build at record time, query
at event time. `rstar` crate is good.

Cache invalidation: tied to the reactive subscription set of each
sub-block. Already designed.

## Recommendations, ranked

1. **Persist Skia GPU pipeline cache to disk.** Eliminates the
   "first paint of an unseen primitive" stutter on Windows D3D12.
   Effort: S.
2. **Window-level damage skip — don't render unchanged frames.**
   Massive battery and CPU saving on idle UIs. Effort: S.
3. **Pre-warm glyph atlas with system font at body sizes during
   init.** Faster first paragraph. Effort: S.
4. **Build the renderer behind a thin trait so Vello swap is on the
   table in 12 months.** Effort: M now, deferred swap option.
5. **Pin the GPU backend per-platform; cache the pick.** D3D12 on
   Windows, Metal on macOS, Vulkan on Linux. Effort: S.
6. **Subtree damage tracking with pre-flattened static regions.**
   Per the roadmap. Effort: L.
7. **Disable Metal validation in release.** Effort: trivial.
8. **Adopt FIFO_RELAXED + VRR detection on supporting platforms.**
   Effort: S.
9. **Frame budget telemetry exposed to scheduler.** Effort: M.
10. **Headless raster surface for tests.** Effort: trivial.

What to defer:

- Switching to Vello.
- Implementing your own tessellation.
- HDR pipeline.
- AV1 frame timing for video integration.
