# 05 — Rendering and GPU

The renderer is what users see. It is also where the abstractions are leakiest: GPU drivers vary, color management is a swamp, and every "simple" choice has a microsecond price tag.

---

## D-040 — Renderer

**Decision.** Which 2D rendering library?

**Options.**

- **Skia** (`skia-safe`).
- **Vello** (Rust, GPU-compute-based).
- **Impeller** (Flutter; not yet stand-alone).
- **Custom on `wgpu`.**
- **Pathfinder 3** (mostly defunct).

**Tradeoff matrix.**

| Option | Maturity | Text quality | Filter / effect set | Mobile readiness | Build pain |
|---|---|---|---|---|---|
| Skia | ++ | ++ | ++ | ++ | − |
| Vello | + | + (recent) | + | 0 | + |
| Impeller | 0 (coupled to Flutter) | ++ | + | ++ | −− |
| Custom wgpu | n/a | n/a | n/a | + | −− |

**Deep dive.**

Skia is the only 2D library that ticks every box: hardware-accelerated path rendering, world-class text shaping (HarfBuzz integration), rich filter/effect set (blur, color matrix, displacement maps), proper color management, mobile-tested (it's Android's renderer), web-tested (Chromium uses it via SkiaCanvas, Flutter uses it as default Engine, plus CanvasKit for browsers). The cost is build pain (Skia uses GN, not Cargo; the `skia-safe` crate handles this with prebuilt binaries on Tier-1 platforms).

Vello is Rust-native and architecturally interesting: instead of running a path tessellator on CPU and then submitting triangles to the GPU, Vello does the path computation *on the GPU* via compute shaders. This lets it scale to thousands of vector primitives per frame in ways Skia cannot. The catch: Vello is younger, the text path is being rebuilt with `parley` (Linebender's HarfBuzz-equivalent), and filter effects are sparser. For Carbon, Vello is a v3 candidate when it matures and the mobile/web stories firm up.

Impeller is Flutter-coupled and not viable as a standalone library. Custom wgpu is a years-of-work undertaking — wgpu gives you the GPU, but you need to write a path tessellator (Lyon helps), text shaping (re-bind HarfBuzz), filter effects, blend modes, and color management. The ROI for Carbon is negative.

A subtle point about Skia's GPU backends: GANESH (the legacy GL/Vulkan/Metal backend) is being supplanted by GRAPHITE (the new D3D12/Metal/Vulkan/WebGPU backend). GRAPHITE is more efficient (better command-buffer batching, less driver overhead) and is what Flutter is migrating to. Carbon should target GANESH initially (more mature, better tested) and follow Skia's GRAPHITE rollout for the v2 perf pass.

**Verdict.** **Skia via `skia-safe`, GANESH backend.** GRAPHITE in v2. Flips only if Vello matures faster than expected.

**Confidence.** High. **Rank.** ★★★★★

---

## D-041 — GPU API

**Decision.** Which GPU API does Skia talk to?

**Options.** Metal (Apple); D3D12 (Windows); Vulkan (Linux/Win/Android); OpenGL (legacy fallback); WebGPU (web).

**Tradeoff matrix.**

| Option | Driver maturity per OS | Skia support | Carbon use |
|---|---|---|---|
| Metal | ++ on Apple | ++ | macOS, iOS |
| D3D12 | ++ on Windows | ++ | Windows |
| Vulkan | + on Linux, varies on Win | ++ | Linux, Windows fallback |
| OpenGL | ++ everywhere, legacy | ++ | fallback only |
| WebGPU | + (improving) | + (Graphite) | web target v2 |

**Deep dive.**

The "right" GPU API per OS has converged: Metal on Apple, D3D12 on Windows, Vulkan on Linux and Android. Each has been tuned by its OS vendor for years and is the native path. OpenGL still works everywhere but is slowly deprecating (macOS marked it deprecated in 2018; Apple does not optimize further). The cost of using OpenGL is real: the driver does CPU-side work that newer APIs hand to the application — building command buffers, validating bindings, syncing resources. On a low-end Intel iGPU on Windows, the GL→D3D wrapper (ANGLE) is two layers of abstraction; switching to native D3D12 reduces CPU overhead by 10–30% in heavy-draw apps.

Skia abstracts these via its `GrBackendContext`, so you pick at startup based on platform. Vulkan on Linux requires bootstrapping (loading the loader, picking a physical device, creating queues). Crates like `ash` + `vk-sync` help; for Carbon, Skia's own bring-up code is the simplest path.

**Verdict.** **Per-OS native API (Metal/D3D12/Vulkan), with OpenGL fallback for old Linux drivers.** Flips never; follows Skia upstream guidance.

**Confidence.** Medium. **Rank.** ★★★★

---

## D-042 — Scene-graph shape

**Decision.** Retained tree, immediate-mode, or hybrid?

**Options.**

- **Retained tree** (current SwiftUI / Compose / Carbon).
- **Immediate mode** (egui, Dear ImGui).
- **Hybrid** (Compose + Layer-Coordinator-style).

**Tradeoff matrix.**

| Option | State management | Frame cost when nothing changes | Animation friendliness | Inspectability |
|---|---|---|---|---|
| Retained | + | ++ (skip frames) | ++ | ++ |
| Immediate | ++ (no state) | − (recompute every frame) | + | − |
| Hybrid | + | + | + | + |

**Deep dive.**

An immediate-mode UI (egui) rebuilds the entire UI structure every frame from a procedure that returns "if you click here, do that". State is held by the application, not the framework. This is glorious for tooling and game UIs where you redraw 60+ times a second anyway and the tree is small. The cost: any sufficiently complex production app does *not* want to rebuild the layout tree from scratch every frame, and the per-frame allocation cost on a 5000-node tree is real.

Retained trees keep the structure between frames and only mutate what changed. Reactivity (signals) tells you what changed; the scene graph applies the change; layout reuses cached measurements; paint replays the unchanged op-lists with new transforms. When *nothing* changed, paint runs in microseconds (just present the same surface). This is what 60 fps idle UIs need to deliver minimal CPU and minimal battery.

Carbon's Solid-derived reactivity is fundamentally retained-tree-friendly: signal writes target specific subtrees. An immediate-mode bolt-on for diagnostics or game-style overlays is fine to add later via a `draw {}` block, but the foundation must be retained.

**Verdict.** **Retained tree of immutable nodes; `draw {}` block for ad-hoc immediate paint.** Flips never.

**Confidence.** Medium. **Rank.** ★★★★★

---

## D-043 — Damage tracking

**Decision.** How is "what to repaint this frame" computed?

**Options.**

- **Rect-list dirty regions, unioned and clipped.**
- **Tile invalidation only.**
- **Full redraw every frame.**
- **Hierarchical dirty flags + region.**

**Tradeoff matrix.**

| Option | Wasted GPU work | CPU bookkeeping | Implementation complexity |
|---|---|---|---|
| Rect lists | + | + | + |
| Tile only | 0 | ++ | + |
| Full redraw | −− | ++ | ++ (trivial) |
| Hierarchical | ++ | + | − |

**Deep dive.**

A signal change typically affects a small subtree: a counter component, a tooltip, a list item. Repainting only that subtree's bounding rect saves substantial GPU work on big windows. The bookkeeping is straightforward: each `commit()` tracks which nodes' bounds changed, the renderer unions those into a dirty rect list, the GPU paint pass uses scissor rects to clip drawing to those regions.

The subtlety is *transparent overlays*. If a translucent tooltip moves over a region, that region needs full repaint of everything beneath plus the tooltip — the dirty rect must be unioned over both old and new positions. Skia handles this with a "save/restore + clip" pattern; the rect list calculation must be aware of opacity.

Tile-based invalidation (Skia's deferred display lists, Chromium's compositor) divides the surface into tiles (typically 256×256), tracks dirtiness per tile, and only re-rasterizes dirty tiles. This is necessary when individual frames are large (browser pages) but overkill for an app where the entire window is typically redrawn at once anyway. The overhead of maintaining tile metadata can outweigh the saving.

**Verdict.** **Rect-list damage with hierarchical dirty flags. Tiles only if measured win.** Flips if Carbon ever embeds long-scrolling content (then tiles win).

**Confidence.** Medium. **Rank.** ★★★★

---

## D-045 — Text shaping

**Decision.** What does the text shaping pipeline look like?

**Options.**

- **HarfBuzz (via Skia), ICU for bidi/segmentation.**
- **`rustybuzz` (pure-Rust HarfBuzz port).**
- **`swash` + `cosmic-text`.**
- **Platform-native (CoreText, DirectWrite).**

**Tradeoff matrix.**

| Option | Script coverage | Latency | Cross-platform consistency | Dependency footprint |
|---|---|---|---|---|
| HarfBuzz/Skia | ++ | + | ++ | bundled in Skia |
| rustybuzz | ++ | + | ++ | + |
| swash/cosmic-text | + (improving) | ++ | ++ | + |
| Platform-native | depends per OS | + | − | ++ |

**Deep dive.**

Text shaping is the process of turning a Unicode string + a font + a script into a sequence of glyphs with positions. HarfBuzz is the reference implementation; it handles every script's ligature/cluster/positioning rules including complex Indic, Arabic, Mongolian. Skia bundles HarfBuzz already, so using it is free.

Platform-native shaping (CoreText on macOS, DirectWrite on Windows) gives you per-OS font fallback — when a string contains a glyph the chosen font lacks, the OS searches the system font set for a match. This is hard to replicate cross-platform but matters for emoji, CJK, etc. Carbon should use HarfBuzz for shaping but the OS font enumeration APIs for fallback.

`cosmic-text` + `swash` is the all-Rust text stack used by Iced and several other pure-Rust GUIs. It is good and improving but has gaps (some Indic scripts, some emoji clustering). Since Skia bundles HarfBuzz, there is no upside to switching.

**Verdict.** **HarfBuzz via Skia for shaping, ICU for segmentation, OS APIs for font fallback.** Flips only if pure-Rust dependency footprint becomes a hard constraint.

**Confidence.** High. **Rank.** ★★★

---

## D-047 — Color management

**Decision.** What color pipeline does Carbon present?

**Options.**

- **sRGB linear pipeline, opt-in P3/HDR.**
- **sRGB throughout (no linearization).**
- **Display-P3 default with sRGB fallback.**
- **scRGB extended-range (HDR-ready).**

**Tradeoff matrix.**

| Option | Correctness | Performance | Compatibility | Authoring complexity |
|---|---|---|---|---|
| sRGB linear | ++ | + | ++ | + |
| sRGB only | − | ++ | ++ | ++ |
| P3 default | + | + | + | − |
| scRGB | ++ | + | + | − |

**Deep dive.**

Mathematically correct compositing (alpha blending, gradients, blurs) requires linear-light values. sRGB-encoded values are gamma-encoded — the byte 128 is *not* halfway between 0 and 255 in luminance. Compositing in encoded space gives muddy mid-tones, dark anti-aliased edges, and incorrect brightness for translucent overlays. The fix: when reading sRGB textures, decode to linear; do all blending in linear; encode back to sRGB at present time.

Skia has had `SkColorSpace` for years and does the right thing if you set up surfaces correctly. The cost is one extra shader op (the encode/decode) and 16-bit-per-channel intermediate buffers if you want to preserve precision. On modern GPUs this is essentially free.

P3 / HDR is a different axis. P3 is a wider gamut — colors that don't fit in sRGB. macOS displays are P3 by default since 2016. To take advantage, your render target uses an extended color space, your shaders work in linear with extended range, and the OS compositor maps to the display's gamut. This is opt-in for now (per-app or per-image); HDR (`scRGB`) is opt-in further. The pipeline supports it for free if linear is already the internal representation.

**Verdict.** **sRGB linear pipeline default. P3/HDR opt-in via per-window flag.** Flips never.

**Confidence.** Medium. **Rank.** ★★★

---

## D-048 — Vsync model

**Decision.** How does Carbon synchronize frames to the display?

**Options.**

- **OS compositor-driven** (DisplayLink on macOS, DXGI flip-model on Windows, Wayland frame callbacks).
- **Custom timer with vsync probe.**
- **Always full-throttle, drop frames late.**

**Tradeoff matrix.**

| Option | Smoothness | Battery | Variable-refresh-rate support |
|---|---|---|---|
| OS compositor | ++ | ++ | ++ |
| Custom timer | + | + | − |
| Full throttle | + | −− | + (if fast enough) |

**Deep dive.**

A modern OS compositor *tells* you when the next vblank is — macOS via `CADisplayLink` / `CVDisplayLink`, Windows via `DXGI_SWAP_EFFECT_FLIP_DISCARD` and `IDXGIOutput::WaitForVBlank`, Wayland via `wl_surface::frame` callbacks. Wiring the scheduler to these signals means: (a) frames are produced exactly when the display can show them, (b) on idle the scheduler is in `wait` state with zero CPU, (c) on variable-refresh displays (ProMotion, G-Sync) you adapt automatically.

A custom timer (e.g., a 16.67 ms `tokio::time::interval`) approximates this but drifts relative to vblank — sometimes you produce a frame just before vblank (smooth) and sometimes just after (extra latency until the next vblank). On VRR displays, you cannot adapt because you do not know what the actual refresh rate is.

**Verdict.** **OS compositor-driven.** Flips never.

**Confidence.** Medium. **Rank.** ★★★

---

## D-049 — GPU command encoding

**Decision.** How are GPU commands recorded and submitted?

**Options.**

- **Per-frame builder, no persistence** (Skia's default).
- **Persistent command buffers, recorded once, replayed.**
- **Hybrid: persistent for static parts, fresh for dynamic.**

**Tradeoff matrix.**

| Option | CPU overhead | GPU memory | Flexibility |
|---|---|---|---|
| Per-frame | + | ++ | ++ |
| Persistent | ++ | − | − |
| Hybrid | ++ | + | + |

**Deep dive.**

Skia's GANESH backend records GPU commands every frame from the SkPicture / DisplayList. This is fine when CPU is not the bottleneck. For complex scenes, GRAPHITE introduces precompiled "task graphs" that can be reused across frames if the scene structure is unchanged.

Carbon's compile-time scene flattening (a v2 goal) maps naturally to persistent command buffers: at build time, the static parts of a view become a `Recording` that's replayed; reactive bindings inject only the dynamic parameters via uniforms or push constants. This is a huge win for complex but mostly-static UIs (settings pages, dashboards).

For v1, per-frame encoding is simpler and Skia handles it. v2 layers persistent recordings on top.

**Verdict.** **Per-frame builder v1; persistent recordings for static subgraphs in v2.** Flips never.

**Confidence.** Medium. **Rank.** ★★★

---

## D-050 — Subpixel AA

**Decision.** Use subpixel (LCD) antialiasing for text?

**Options.** LCD always; LCD when DPI ≤1.5; grayscale always.

**Tradeoff matrix.**

| Option | Sharpness on low DPI | Sharpness on high DPI | Animation/transform compat |
|---|---|---|---|
| LCD always | ++ | + | − (smears under transform) |
| LCD ≤1.5 | ++ | + | + |
| Grayscale | + | ++ | ++ |

**Deep dive.**

Subpixel AA exploits the RGB stripe pattern of LCD displays — by treating each subpixel as 3× the horizontal resolution of a pixel, you can produce text that looks crisper than pure grayscale antialiasing at low DPI. The downsides: it doesn't work on rotated text, on transforms, on displays with non-RGB-stripe layouts (some OLEDs are pentile, displayed sideways, etc.), and on macOS Apple disabled it in Mojave because high-DPI displays no longer needed it.

The pragmatic rule: enable LCD AA only when DPI is low enough to need it (below ~150 DPI, roughly 1.5× scaling) and when text is axis-aligned. Skia handles this; Carbon just needs to set the right `SkPaint::setLCDRenderText` based on the per-window DPI.

**Verdict.** **LCD when DPI ≤1.5 and text is axis-aligned; grayscale otherwise.** Flips never.

**Confidence.** Medium. **Rank.** ★★
