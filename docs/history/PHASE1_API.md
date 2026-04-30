# Phase 1 GPU canvas - API surface

Stable interfaces other Phase-N agents will consume.

## Rust API (`runtimes/mini/src/gpu.rs`)

### `Gpu`
Process-global, lazy-initialized wgpu handle.

```rust
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// Idempotent. First call constructs the device (~150-250 ms on
    /// Windows D3D12). Subsequent calls hit the `OnceLock` fast path.
    /// Returns `Err` if no DX12 adapter is available.
    pub fn get() -> anyhow::Result<&'static Gpu>;
}
```

### `CanvasSurface`
Owned offscreen RGBA8 texture + reusable readback buffer. Always
`RENDER_ATTACHMENT | COPY_SRC`. Per-frame readback into `last_pixels`
is what makes the non-invasive composite path work.

```rust
pub struct CanvasSurface { /* ... */ }

impl CanvasSurface {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Self;
    pub fn width(&self) -> u32;
    pub fn height(&self) -> u32;
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32);

    /// LoadOp::Clear render-pass on the offscreen texture.
    pub fn clear(&mut self, gpu: &Gpu, r: f32, g: f32, b: f32, a: f32);

    /// Phase 2 hook. Walks the command list and dispatches each.
    /// Phase 1 only handles `DrawCommand::Clear`.
    pub fn execute_commands(&mut self, gpu: &Gpu, cmds: &[DrawCommand]);

    /// Copy texture -> mappable buffer -> CPU. ~1-2 ms at 1080p on iGPU.
    /// Returns `last_pixels` (cached) when `dirty == false`.
    pub fn read_pixels(&mut self, gpu: &Gpu) -> &[u8];
}
```

### `DrawCommand` (Phase 2 vocabulary)
This enum is the contract between the three.js renderer (Phase 2) and
the wgpu surface. **Phase 2 should expand this enum** rather than
inventing a parallel API.

```rust
#[derive(Debug, Clone)]
pub enum DrawCommand {
    /// Phase 1: clear surface to RGBA color.
    Clear { rgba: [f32; 4] },
    // Phase 2 extensions (proposed):
    //   DrawIndexed { pipeline_id, vbo_id, ibo_id, index_count, ... }
    //   SetUniform   { binding, data: Vec<u8> }
    //   SetViewport  { x, y, w, h }
    //   ...
}
```

Phase 2's renderer should:
1. Build pipelines / buffers / textures via direct `Gpu::get()` access (one-time).
2. Translate three.js scene-graph nodes into a `Vec<DrawCommand>` per frame.
3. Hand the vector to `CanvasSurface::execute_commands`.

### Process-global registry helpers

These are the bridge between JS-side ids and Rust-side `CanvasSurface`s.

```rust
pub fn create_surface(width: u32, height: u32) -> anyhow::Result<u32>;
pub fn resize_surface(id: u32, width: u32, height: u32) -> anyhow::Result<()>;
pub fn clear_surface(id: u32, r: f32, g: f32, b: f32, a: f32) -> anyhow::Result<()>;
pub fn destroy_surface(id: u32);
pub fn read_surface_pixels(id: u32) -> Option<(u32, u32, Vec<u8>)>;
pub fn surface_exists(id: u32) -> bool;
pub fn is_initialized() -> bool;  // true iff Gpu::get() has succeeded once
```

## JS host bindings (declared by `runtimes/mini/src/main.rs`)

Available on `globalThis` after the runtime sets up `register_host_imports`. The first call to `__carbon_canvas_create` lazy-initializes the wgpu device.

```ts
declare const __carbon_canvas_create:  (width: number, height: number) => number;  // returns id (0 on failure)
declare const __carbon_canvas_resize:  (id: number, width: number, height: number) => void;
declare const __carbon_canvas_clear:   (id: number, r: number, g: number, b: number, a: number) => void;
declare const __carbon_canvas_destroy: (id: number) => void;
```

## JSX intrinsic (`packages/mini-runtime/src/index.ts`)

```tsx
<canvas
  width={400}
  height={300}
  onReady={(info) => { /* info.id is the canvas surface id */ }}
  ref={(node) => { /* node.canvasId is the surface id, once available */ }}
/>
```

`onReady` fires exactly once per surface lifetime (when both width and height arrive and the wgpu surface has been created). `ref` is invoked synchronously by Solid; the user reads `node.canvasId` after `onReady` (or at any later time once the surface is bound).

`width` and `height` props can change dynamically. The runtime detects this and calls `resize_surface` rather than recreating.

## Lifecycle

| event                            | Rust state                  | JS state                                |
|---|---|---|
| `<canvas>` JSX created           | nothing yet                 | `CmNode { tag: "canvas", canvasId: undefined }` |
| width AND height applied         | `Gpu::get()` runs (lazy)    | `canvasId = N`, `__cm_set_prop("canvas_id", N)` |
|                                  | `CanvasSurface` allocated   |                                                   |
| width/height re-applied          | `resize_surface(N, w, h)`   |                                                   |
| `__carbon_canvas_clear(N, ...)`  | `clear_surface` -> queue submit |                                              |
| paint loop (any redraw)          | `read_surface_pixels(N)` if dirty; tiny-skia blits | n/a                       |
| element unmounts                 | `destroy_surface(N)`        | `canvasReadyHandlers.delete`                      |

## Constraints / known issues
- `read_pixels` blocks the paint thread until the GPU completes the prior submit. At 400×300 / 1080p this is ~2 ms / ~8 ms. For Phase 2, consider triple-buffering the readback or using async map + a one-frame stale composite.
- The blit currently CPU-side premultiplies RGBA -> tiny-skia's premultiplied format and writes one pixel at a time. SIMD'ing this loop is the easiest 2-3× win when Phase 2's actual draw content makes the readback interesting.
- Layout box vs canvas pixel size: Phase 1 clips when they don't match. Phase 2 should add nearest/bilinear scaling on the CPU blit path (or render at the layout-box pixel size to begin with).
