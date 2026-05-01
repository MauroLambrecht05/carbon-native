# Extract wgpu from the kernel into the canvas plugin

The single biggest source of kernel bloat. wgpu, with the `dx12+wgsl` features enabled, contributes about 2.5 MB to the kernel binary. It's currently statically linked in `runtimes/mini/Cargo.toml` — a leftover from when the canvas-rendering work happened inside the kernel before the plugin architecture was settled. Now that plugins exist as a stable concept, the GPU pipeline can live in a plugin, and apps that don't need GPU canvas don't pay the binary-size cost.

This file describes what the move looks like, what it costs, what it buys, and what risks need to be managed.

## What gets moved

Everything wgpu-touching in the current kernel:

- The wgpu Cargo dependency and its feature gates (`dx12`, `wgsl`).
- The `pollster` dependency (used to block on wgpu's async adapter/device requests during lazy init).
- The `bytemuck` dependency (used for typed-buffer transmutes; currently transitive through wgpu but pinned).
- The lazy GPU adapter/device initialization code in the kernel (currently triggered on first canvas element).
- The canvas-element rendering glue.

What stays in the kernel:

- The `<Canvas>` JSX element as a JSX intrinsic. The element exists; what happens when you render one is a plugin call.
- The plumbing for a plugin to deliver pre-rendered pixmaps or texture buffers back to the kernel for compositing into the tiny-skia paint surface.

The architectural shape: the kernel doesn't know what GPU is. It knows there's a `<Canvas>` element type. When one is rendered, a registered handler (the `carbon-canvas` plugin, if loaded) gets called with the element's drawing instructions. The plugin produces a pixmap. The kernel composites that pixmap into the right rectangle of the paint surface. Same shape as how `carbon-image` delivers decoded image bytes today.

## The new `carbon-canvas` plugin

Lives in its own Cargo workspace, ships as a separate cdylib, declared in app's `carbon.toml [plugins]` only when the app uses canvas elements. Crate structure:

```
carbon-canvas/
├── Cargo.toml      # cdylib + rlib, depends on wgpu, pollster, bytemuck
├── src/
│   ├── lib.rs      # carbon_plugin_entry implementation
│   ├── adapter.rs  # wgpu adapter/device lifecycle
│   ├── canvas.rs   # <Canvas> element handler
│   └── ...
├── plugin.toml     # manifest with capability declarations (gpu.compute, etc.)
└── tests/
    └── integration.rs
```

Built as `crate-type = ["cdylib", "rlib"]` so integration tests can link against the same code path. Per-platform DLLs go into the signed-tar bundle (`03-plugin-system/distribution-format.md`).

Capability declarations: probably `gpu.compute` (a new kind, gates GPU access) plus whatever the canvas API surface ends up needing. Probably `gpu.limits` for memory caps. Detailed in `04-security-and-capabilities/` once the canvas plugin's API surface is finalized.

## What changes for app authors

For apps that **don't** use canvas: nothing. The plugin isn't loaded; the kernel runs unchanged. Save 2.5 MB.

For apps that **do** use canvas: they declare `[plugins.carbon-canvas]` in their `carbon.toml` and import `<Canvas>` from `@carbon/plugin-canvas` (or wherever the JSX element binding lives). The first canvas instantiation triggers `dlopen` of the plugin; the wgpu adapter/device init happens then. Subsequent canvas elements reuse the loaded plugin.

The cost paid by canvas-using apps: the 2.5 MB sits in the plugin DLL instead of the kernel. Total deployed app size is unchanged for them. They also pay the ~5 ms of wgpu adapter/device init the first time a canvas renders — but that cost was paid at kernel startup before, just earlier in the run. Net: same cost for canvas apps, big savings for non-canvas apps.

## Migration risks

A few things can go wrong during this move:

**The kernel-to-plugin handoff for pixmap data.** Today the canvas-rendering path produces a tiny-skia pixmap directly inside the kernel and writes into the kernel's paint surface. The plugin path needs to either deliver the rendered pixmap as bytes (cross-DLL allocation question — handled by the host_alloc/host_free helpers per the plugin ABI) or deliver a wgpu texture handle that the kernel knows how to composite. The first is simpler; the second is faster. v1 ships the simpler one; the texture-handle path is a v1.1 optimization if profiling says it's worth it.

**Per-frame plugin invocation cost.** Per `03-plugin-system/sandboxing-tiers.md`, per-frame plugins (`before_paint` / `after_paint`) must stay in-process — subprocess IPC for those would burn the frame budget. The canvas plugin is per-frame in some apps (animated scenes). It must remain in-process. This is fine — it's already in-process — but be aware that this constraint won't change.

**Adapter/device lifecycle across hot reload.** When the canvas plugin is hot-reloaded during dev, the wgpu adapter and device handles in the old version of the plugin become invalid. The plugin must serialize its state (or accept loss) per the `Persist` trait pattern (`03-plugin-system/hot-reload.md`). For canvas, "loss" is fine — the next render produces a fresh adapter; nothing in the canvas state is irreplaceable.

**Test coverage.** Today wgpu tests exist inside the kernel. They migrate to the plugin's `tests/` directory. The mock host harness (`carbon-plugin-test`) needs to support whatever the canvas plugin needs. Probably a few days of plumbing.

## What about Vulkan, Metal, GL backends?

The current kernel has only `dx12+wgsl` enabled (Windows-host today). When the canvas plugin lands, it inherits this — only the dx12 backend, no Vulkan or Metal. For cross-platform support, we'll need to enable additional backends (`vulkan` for Linux, `metal` for macOS), each adding several MB to the plugin's binary. The plugin can do this via Cargo features: `carbon-canvas` ships per-platform variants with the right backend, or one universal binary with all three backends.

The right answer is probably **one plugin DLL per platform** (in the signed tar bundle) with the right backend for that platform — `carbon-canvas/linux-x86_64.so` has Vulkan; `carbon-canvas/macos-aarch64.dylib` has Metal; `carbon-canvas/windows-x86_64.dll` has dx12. The plugin distribution format already supports per-platform binaries; we just use it.

This means the kernel has even less to know about — the canvas plugin handles GPU-backend selection internally per platform.

## Effort estimate

The work breakdown:

- **Refactor the kernel's `paint::paint` to allocate the Pixmap externally** so plugins can hand back a pre-rendered Pixmap to be composited. This is currently entangled with kernel-internal canvas rendering; the entanglement needs unpicking. About 1–2 weeks.
- **Move wgpu init code, canvas element handler, and per-frame paint integration to a new `carbon-canvas` crate.** About 1 week.
- **Update demo apps** (`canvas-demo`, `3d-scene-explorer`) to declare the plugin and import the JSX bindings from the plugin. About 2–3 days.
- **CI matrix updates** to build the plugin per platform and include in the kernel-binary regression test. About 1 week.

Total: about 3 weeks. Single contributor could plausibly land this in a sprint; in parallel with other work, more like 4–6 weeks.

## Outcome we're tracking

After extraction: kernel binary drops from ~6.3 MB to about 3.8 MB. (Removing 2.5 MB of wgpu, with 0–100 KB of small additions for the plugin-glue path.)

That's still over budget — extraction of audio (`extract-audio.md`) and image (`extract-image-decoders.md`) is required to get further. But this single move is the largest individual cut, so it's the right one to start with.

A side benefit: the kernel no longer transitively depends on `windows-rs 0.62` (which wgpu 27 requires). That makes the rest of the kernel's Cargo tree more flexible for upgrade. Today wgpu 29 fails to build because gpu-allocator 0.28 still wants windows-rs 0.58, and there's a transitive conflict. Pulling wgpu out of the kernel removes the constraint entirely on the kernel side.

## Open sub-questions

1. **Does the canvas plugin own its own adapter/device, or is there a way to share one across multiple GPU plugins?** Today there's only one GPU plugin (canvas). If a second one exists later (an `carbon-video` plugin doing GPU-based decoding, say), they'd want to share the adapter. v1 ships per-plugin adapter; cross-plugin sharing is a v2 design problem.
2. **Does the plugin handle high-DPI / monitor change / GPU device-loss recovery?** All of these are real and ugly. Most apps don't hit them; the ones that do need a story. v1 plugin handles "device lost" by re-creating the adapter and printing a warning; sophisticated apps can extend.
3. **What's the JSX-binding shape for `<Canvas>`?** Probably the plugin exports `Canvas` as a JSX element factory. The JSX runtime in the kernel resolves intrinsic element names and calls the plugin. This is straightforward but needs to be specified.
4. **Backwards compatibility during transition?** During the migration, can the kernel temporarily contain the old in-kernel canvas path AND load the plugin? Probably yes for one minor version, with a compile-time feature flag. After the next minor, drop the in-kernel path.
