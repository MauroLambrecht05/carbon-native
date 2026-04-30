# Canvas plugin and wgpu

This file is the brief for the escape hatch. tiny-skia covers the typical desktop-app workload (form-heavy, text-heavy, low-animation). For the apps that genuinely need GPU compute — particle systems, real-time video filters, 3D scenes, complex animated effects, anything that demands multi-MP-per-frame fill rate at 60+ Hz — the answer is the `carbon-canvas` plugin, which owns wgpu and lives outside the kernel.

The relationship between this file and `02-binary-size-and-cold-start/extract-wgpu.md` is: that file is about the binary-size extraction work — moving wgpu out of the kernel and into a plugin. This file is about the renderer-side integration: how the kernel and the canvas plugin coordinate to composite GPU-rendered content into the otherwise-CPU-rastered paint surface, what the JSX surface looks like, what the per-frame protocol is, and what apps that use the canvas plugin actually look like.

The two files cross-reference each other; both are needed to understand the full picture. Read them in order: the extraction work in `02-binary-size-and-cold-start/extract-wgpu.md` first (the why and how of moving wgpu out), this file second (what the kernel does once wgpu is out).

## What problem the canvas plugin solves

The architecture commits to tiny-skia + softbuffer for the kernel. CPU rasterization is a great default for the vast majority of desktop apps and is the load-bearing choice that keeps our binary small and our rendering deterministic. But "the vast majority" is not "all." Some apps need GPU.

Concrete cases:

A 3D scene viewer (the `3d-scene-explorer` demo app). 3D rendering on CPU is doable but is multi-orders-of-magnitude slower than on GPU; even a simple textured cube at 60 Hz at modest resolution starts pushing CPU budget. The kernel's tiny-skia path can't do 3D at all; the kernel doesn't even define what "3D" means.

A real-time video filter. Webcam preview with a blur or color-correction. The CPU can do this for 480p; can struggle for 1080p; cannot do 4K. GPU can do all three.

A particle system. A few hundred particles is fine on CPU; ten thousand needs GPU compute.

A custom-rendered chart or visualization that needs sub-pixel-precise antialiasing on thousands of paths. CPU can do it but at noticeable cost; GPU is faster.

A game-style UI with heavy visual effects (frosted-glass blurs, depth-of-field on overlays, complex animations).

For apps in any of these categories, the kernel's rendering path is not enough. The escape hatch is the `carbon-canvas` plugin: a JSX element type the app uses for the GPU-rendered subtree, a plugin loaded only by apps that use it, and the wgpu-backed pipeline that does the actual GPU work. Apps that don't use canvas don't pay the cost (the plugin isn't loaded, the 2.5 MB of wgpu isn't in the binary, the GPU isn't initialized).

## What the kernel knows about canvas

The kernel knows three things, none of them GPU-specific:

The kernel knows the `<Canvas>` JSX element name. It's an intrinsic — the JSX runtime in the kernel resolves the name to a special render path, the same way it resolves `<Button>` or `<TextInput>` to their stdlib components. The intrinsic is a placeholder; it doesn't do anything by itself.

The kernel knows there's a registration interface for "canvas handlers." When the `carbon-canvas` plugin loads, it registers itself as the handler for `<Canvas>` elements. Without the plugin, no handler is registered, and rendering a `<Canvas>` element produces a clearly-marked "canvas plugin not loaded" placeholder rectangle (with an error in dev mode).

The kernel knows how to composite a pixmap (or, in the optimized path, a texture handle) into its paint surface at a specified rectangle. The plugin produces pixmaps or textures; the kernel blits them. This is the same compositing path the kernel uses for image content from the `carbon-image` plugin and for cached subtree pixmaps from `damage-tracking.md`'s Tier 3.

That's all. The kernel doesn't know what wgpu is. It doesn't know what shaders are. It doesn't know what an adapter or a device is. It doesn't even know GPU is involved in producing the pixmap; it just knows the plugin produced one.

## What the canvas plugin owns

The plugin owns everything wgpu-related. Cargo-dependency-wise: `wgpu` (with backend feature gates per-platform), `pollster` (for sync-blocking on async wgpu adapter init), `bytemuck` (for typed-buffer transmutes), and whatever else the plugin's GPU pipeline needs. Per `02-binary-size-and-cold-start/extract-wgpu.md`, this is on the order of 2.5 MB plus.

The plugin owns adapter and device lifecycle. When the first `<Canvas>` element renders, the plugin lazily initializes wgpu (picks an adapter, requests a device, sets up a queue). The init cost is a few milliseconds; it happens once per plugin load.

The plugin owns the surface format and color space. wgpu surfaces are typically `Bgra8UnormSrgb`; the plugin produces output in that format and either converts to our sRGB Pixmap format at the boundary (simple, slower path) or hands us a texture handle that the kernel composites directly (more complex, faster path).

The plugin owns shader compilation. Shaders are compiled at the plugin's load time for the static set; user-supplied shaders (if the plugin supports any) are compiled at first use. The first-use compilation is the one that produces "first frame after canvas creation is slow" — a known wgpu pain point, mitigated by pipeline-state-object caching to disk between runs (the `~/.cache/carbon/canvas-pso/` story per the source material).

The plugin owns GPU device-loss recovery. If the user changes their primary GPU, suspends and resumes their laptop, or otherwise causes the device to be lost, the plugin detects it and re-initializes. The kernel doesn't know any of this happened; it just sees the plugin produce pixmaps as before, possibly with one missed frame during recovery.

## The per-frame protocol

When a `<Canvas>` element is in the JSX tree:

The reactive system tracks the inputs to the canvas — props the JSX passes, signals the canvas's draw function reads. When any of them change, the canvas's dirty flag is set.

At paint time, the kernel walks the scene graph. When it reaches a canvas element, it asks the canvas plugin for output: "this canvas, with these inputs, at this size — give me a pixmap." If the canvas isn't dirty since last frame, the plugin returns a cached pixmap; if it is dirty, the plugin runs its draw function on the GPU and returns a fresh pixmap.

The kernel composites the pixmap into the paint surface at the canvas's laid-out rectangle. This is a straightforward image blit; tiny-skia handles it as it would any other image.

The kernel proceeds with the rest of the scene-graph paint. Other content above or below the canvas in z-order is painted by tiny-skia normally.

The simple version of the protocol: the plugin produces a `Pixmap` (RGBA bytes); the kernel composites the pixmap. This is what v1 ships.

The faster version: the plugin produces a texture handle (a wgpu texture exposed as a platform-specific shared handle — `ID3D11Texture2D` on Windows, `IOSurface` on macOS, DMABUF on Linux) and the kernel composites by sampling the texture during its own paint. This skips a GPU-to-CPU readback on the canvas plugin side and a CPU-to-paint-surface copy on the kernel side. The trade-off: it requires the kernel to support GPU-shared-memory compositing, which means... the kernel partially uses a GPU. Not zero-GPU-in-kernel.

The middle version: the canvas plugin uses GPU but reads back to CPU at frame boundary; we composite CPU-to-CPU; the kernel stays GPU-free. This is the simple version above. Worse fill rate than the texture-handle path; better architectural cleanness.

The right answer for v1 is the simple version. The texture-handle optimization is v1.x territory, only worth it if profiling shows the readback-and-composite is the bottleneck for canvas-using apps. Most canvas-using apps will be fine with the simple version, because the canvas is usually a small region of the window (a chart, a scene viewer in one panel) and the readback cost scales with region size.

## What the JSX looks like

The developer-facing API:

```tsx
import { Canvas } from "@carbon/plugin-canvas";

function MyApp() {
  return (
    <Canvas
      width={400}
      height={300}
      onDraw={(ctx, dt) => {
        ctx.clear(0x000000ff);
        ctx.drawTriangle({ /* ... */ });
      }}
    />
  );
}
```

The exact shape of the `ctx` object — is it a wgpu primitive, a higher-level "canvas-2d-on-GPU" abstraction, a 3D-scene-graph API — is a design decision the canvas plugin's own author makes. From the kernel's point of view, the JSX element is a black box; the plugin owns the API it exposes.

Probably the v1 plugin exposes a small "canvas-2d on GPU" API (rectangles, gradients, image blits, but on GPU for high fill rate) for the common case, and exposes raw wgpu primitives for the advanced case (3D, custom shaders). Apps pick the level they need.

The interaction with the rest of JSX: a canvas can be sized by Taffy's layout (width: 100%, height: 200), so the canvas plugin gets called with the laid-out dimensions. The canvas can have JSX siblings positioned over or under it (a button that's positioned absolutely on top of a 3D viewer, for instance); those siblings render normally through tiny-skia. The canvas itself is just a rectangle in the scene-graph that, when painted, calls into the plugin.

## Per-platform plugin variants

The plugin distribution format from `03-plugin-system/distribution-format.md` supports per-platform binaries. The canvas plugin uses this:

`carbon-canvas/windows-x86_64.dll` — wgpu with `dx12+wgsl` backend.
`carbon-canvas/macos-aarch64.dylib` — wgpu with `metal+wgsl` backend.
`carbon-canvas/macos-x86_64.dylib` — wgpu with `metal+wgsl` backend.
`carbon-canvas/linux-x86_64.so` — wgpu with `vulkan+wgsl` backend.

Each per-platform variant is smaller than a universal binary that included all backends. The signed plugin tar bundle ships all four; the loader picks the right one at runtime.

This is also the place where backend-specific features differ. macOS Metal supports unified memory; Windows D3D12 has different best practices for command-buffer batching; Linux Vulkan has device-loss patterns that vary by driver. The plugin's per-platform code can fork on these without the kernel knowing.

## Capabilities

The canvas plugin needs a capability declaration. Something like:

```toml
# in the canvas plugin's manifest
[capabilities.required]
gpu = { compute = true, memory_limit = "256MB" }
```

The application's `carbon.toml` grants:

```toml
[plugins.carbon-canvas]
capabilities = ["gpu.compute", "gpu.memory:256MB"]
```

The exact capability shape lives in `04-security-and-capabilities/`; the principle is that GPU access is a capability, not a default. Apps that don't need GPU don't grant it. The `carbon-canvas` plugin requires it; apps that load `carbon-canvas` grant it; apps that don't load `carbon-canvas` don't grant it; the kernel never has GPU capability.

## Failure modes

**GPU device-loss in the middle of a frame.** The plugin handles internally; one missed frame; warning to dev console. Not visible to user past the missed frame.

**Plugin not loaded but app uses `<Canvas>`.** Render placeholder rectangle with error message; log loud warning. App still runs; canvas regions are blank (or marked).

**Plugin produces a pixmap with wrong dimensions.** The kernel composites at the laid-out canvas rectangle; if the pixmap is the wrong size, we either stretch (visual bug) or refuse and render placeholder (visible error). Probably stretch, with a Tracy warning.

**Per-frame plugin call cost too high.** Per-frame plugins must stay in-process (per `03-plugin-system/sandboxing-tiers.md`). The canvas plugin is per-frame; it stays in-process; the call cost is a function call through the plugin v-table. Should be on the order of 10–100 nanoseconds. If profiling shows it's higher, optimize the v-table dispatch.

**Hot-reload of the plugin during development.** When the canvas plugin's DLL reloads, the wgpu adapter and device handles in the old version of the plugin become invalid. Per `03-plugin-system/hot-reload.md`, the plugin re-initializes on reload. Canvas state is lost (the next render produces a fresh adapter); for development this is fine.

## Effort estimate

The kernel-side work to support the canvas plugin (the `<Canvas>` JSX intrinsic, the plugin handoff, the pixmap compositing) is roughly 2 weeks. Most of it is already in skeleton form because the existing kernel renders canvas content (via the in-kernel wgpu path that we're extracting); the work is to refactor the integration to go through the plugin boundary.

The plugin-side work (the canvas plugin itself) is the substance of `02-binary-size-and-cold-start/extract-wgpu.md` — 3+ weeks per that file. Probably another 2 weeks to design and ship a high-level "canvas-2d on GPU" API the demo apps actually use.

Total: ~7 weeks of focused work. Most of it is in the plugin, not the kernel. The kernel's commitment is small.

## Where this lives in the roadmap

`02-binary-size-and-cold-start/extract-wgpu.md` is the binary-size extraction work. Complementary to this file.

`03-plugin-system/` is the plugin loading, ABI, signing, hot-reload story. The canvas plugin uses everything that epic produces.

`04-security-and-capabilities/` is the capability story. GPU access is a capability defined and enforced there.

`11-stdlib/` is where the canvas plugin lives if we ship it as a first-party stdlib plugin (which we should). The exact placement of "first-party stdlib" vs "canonical plugin" is a stdlib-epic decision.

`16-performance-baselines/` covers the perf gates: a canvas-using benchmark app should hit 60 Hz on the median 2020-laptop on the test corpus.

## Open sub-questions

1. **Pixmap-vs-texture-handle path.** v1 ships the pixmap path. Does v1.x add the texture-handle path? Depends on profiling: if pixmap-readback is the bottleneck for real canvas-using apps, yes; otherwise no. Probably no.

2. **Canvas API design.** The "canvas-2d on GPU" abstraction the plugin exposes — is it Skia-shaped (paths, gradients, paints), is it CSS-shaped (boxes, borders, text), is it 3D-scene-graph-shaped (Three.js-style object/scene/renderer), is it raw-wgpu-shaped (shaders, buffers, pipelines)? Probably some mix. Plugin design question, not kernel question.

3. **Canvas-2d (CPU) alternative.** A `<Canvas2D>` element that uses tiny-skia directly, with a JSX-exposed drawing API, and no GPU at all. Would be smaller (no plugin needed; tiny-skia is already in the kernel) but less powerful. Worth considering if canvas-using apps want only 2D and don't need GPU. Probably v1.x.

4. **Multiple canvas instances sharing one GPU adapter.** Today each canvas plugin instance owns its own adapter; multiple `<Canvas>` elements share the plugin's single adapter. Two canvas plugins would each have their own adapter; sharing across plugins is a v2 design problem.

5. **Off-thread canvas rendering.** A heavy canvas might want to render on a worker thread to avoid blocking the UI. The plugin can spawn worker threads internally; the kernel doesn't care. But the per-frame protocol assumes the canvas is ready by paint time; if the worker is behind, do we paint a stale frame or skip? Probably stale; topic for a follow-up design.

6. **Vello as an alternative GPU 2D engine in the canvas plugin.** Vello is GPU-compute-driven 2D, much smaller than full Skia. If we wanted a GPU 2D path that wasn't full wgpu, Vello + a thin wgpu wrapper might be a smaller alternative. Worth tracking; not a v1 concern.

7. **WebGPU compute kernels.** Apps that want pure compute (no rendering) — running an ML inference, doing parallel image processing, etc. — could use the canvas plugin as a compute-only consumer. Probably worth supporting; the JSX surface might not be `<Canvas>` but `useCompute()` or similar. Not v1.

These are notes; v1 ships the basic kernel-side compositing, the simple pixmap protocol, and the per-platform plugin variants.
