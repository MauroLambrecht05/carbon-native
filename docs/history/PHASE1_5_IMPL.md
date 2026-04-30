# Phase 1.5 GPU Executor - Implementation Notes

Phase 1.5 completes the GPU rendering pipeline in four sub-phases (alpha through
delta). This document covers the integrator phase (1.5delta) architecture, the
wire format, known limitations, and the upgrade path toward Phase 5.

> **Forward reference (Agent 4 / plugin migration).** The GPU canvas
> implementation described below currently lives baked into carbon-mini
> (`runtimes/mini/src/{gpu,executor,geometry,uniforms,material}.rs`). It
> will move to a dedicated plugin DLL (`carbon-canvas`) that consumes the
> plugin loader documented in `docs/PLUGIN_LOADER.md`. Until that
> migration lands, the loader infrastructure is in place but no plugin
> ships — the existing `__carbon_canvas_*` host bindings remain the
> canonical entry points.

---

## Architecture overview

```
JS (rquickjs)
  renderer.render(scene, camera)   <- CarbonRenderer walks THREE.Scene
       |
  DrawCommand[]                    <- typed command list
       |
  CanvasSurfaceExecutor.execute()  <- serializes to JSON + base64
       |
  __carbon_canvas_execute_commands(canvasId, jsonString)   [host binding]
       |
  gpu::execute_commands_json()     <- Rust: parse + dispatch
       |
  CanvasExecutor::execute()        <- single render pass per frame
       |
  wgpu (D3D12 on Windows)         <- actual GPU work
       |
  CanvasSurface::read_pixels()    <- readback to CPU
       |
  paint::blit_rgba()              <- tiny-skia composite into softbuffer
```

The pipeline is intentionally CPU-roundtrip per frame (no async present,
no swapchain owned by wgpu). This matches the "non-invasive composite"
strategy from `docs/history/GPU_PLAN.md` and avoids touching the softbuffer present path.

---

## Executor architecture

### CanvasExecutor (`runtimes/mini/src/executor.rs`)

One `CanvasExecutor` per canvas, lazily created by `CanvasRegistry` on the
first `execute_commands_json` call. Owns:

- **Pipeline cache** (`HashMap<(MaterialKind, Side, u8), wgpu::RenderPipeline>`)
  Keyed by `(MaterialKind, Side, topology_variant)`. Three material kinds (Basic,
  Standard, Phong) x three sides (Front, Back, Double) x four topology variants
  (TriangleList, LineList, LineStrip, PointList) = at most 36 pipelines. In practice
  the spinning-cube demo uses exactly 1: (Standard, Front, TriangleList).

  Pipelines are built lazily on first use and held forever (building is expensive
  ~50-200ms; holding is ~1 KB of GPU object handles). The pre-warm step before
  opening the render pass compiles all pipelines needed for the current frame's
  commands so the borrow-checker's `&mut self` / `&rpass` conflict is avoided.

- **GeometryCache** (`runtimes/mini/src/geometry.rs`)
  Keyed by `geometry_id: u64`. Stores `(vbuf: wgpu::Buffer, ibuf: wgpu::Buffer,
  index_count: u32, index_format: IndexFormat)`. Cache eviction is LRU-like with
  a configurable max-bytes threshold (currently 64 MB). On eviction the oldest
  entry's GPU buffers are dropped (wgpu ref-counts the underlying allocation).

- **Depth texture lifecycle** (`DepthTarget`, lazily allocated)
  Created on the first frame that has renderable commands, sized to the surface.
  Resized (reallocated) whenever the surface dimensions change. Destroyed with the
  executor (when the canvas is `destroy_surface()`'d from JS).

- **Dynamic-offset transform uniforms** (`MeshUniforms`, `runtimes/mini/src/uniforms.rs`)
  The per-mesh transform (model matrix 4x4 + normal matrix 3x3 padded) lives in
  a single large buffer with dynamic offsets. Layout:
  - Each slot: 128 bytes (TRANSFORM_UBO_SIZE), padded to 256 bytes
    (UNIFORM_OFFSET_ALIGNMENT, required by wgpu/D3D12).
  - Capacity: 8192 slots per frame (enough for ~8K unique mesh transforms).
  - Per-frame reset: `mesh_u.reset_for_frame()` rewinds the slot pointer to 0.
    The buffer is NOT cleared - stale slots are never bound because the bind
    call always specifies the slot's dynamic offset.
  - `write_transform_with_offset(queue, model, normal_matrix)` writes to the
    current slot, advances the pointer, and returns the byte offset for the
    `set_bind_group(1, bg, &[offset])` call.

- **Material UBO ring** (`MatRing`)
  Same design as MeshUniforms but for per-material data (color, metalness,
  roughness, etc.). One ring per executor. 4096 material slots at 256 bytes each =
  ~1 MB GPU buffer. Slot size is fixed at 256 bytes (max of all material uniform
  sizes), even though Basic UBO is 32 bytes and Standard is 32 bytes. The overhead
  is ~6x vs packing but avoids a conditional offset calculation per draw.

- **Default textures** (1x1 white `Rgba8Unorm`)
  Materials without a `map` texture bind this 1x1 white placeholder to group(2)
  bindings 1 and 2. The shader multiplies `material.color * texture_sample`, so
  the white default acts as a neutral element that passes the material color through
  unchanged. Sampled with linear filtering (the 1x1 case is trivially correct).

---

## Wire format

### JS side: `packages/carbon-three-renderer/src/canvas-executor.ts`

`CanvasSurfaceExecutor.execute(commands)` serializes `DrawCommand[]` to a JSON
string and calls `__carbon_canvas_execute_commands(canvasId, json)`.

Key encoding decisions:

1. **Matrices as base64**: `Float32Array` views of the 4x4 model matrix and 3x3
   normal matrix are encoded as base64 strings via a 150-LOC inline encoder
   (no `btoa` — rquickjs doesn't have it). The Rust side decodes with an equally
   small inline decoder, reading 4-byte LE floats directly from the raw bytes.

2. **Interleaved vertex stream**: positions, normals, uvs are re-interleaved
   into a single 48-byte-per-vertex packed stream matching the WGSL vertex struct
   contract in `docs/history/PHASE1_5_CONTRACTS.md`. This avoids multiple buffer bindings
   and simplifies the Rust-side geometry upload.

3. **Geometry caching via skip**: if `geometryId` is already in
   `uploadedGeometries: Set<number>`, the `verticesB64` and `indicesB64` fields
   are omitted from the JSON payload entirely. On the Rust side, `decode_b64_field`
   returns an empty `Vec<u8>` for absent or empty fields, and `CanvasExecutor::execute`
   skips the `geometry.upload` call when `m.vertices.is_empty()`. Result: frame 0
   sends ~2587 bytes; all subsequent frames send ~922 bytes for the same 1-mesh scene.

4. **Lights as JSON arrays**: light data (ambient, directional, point) is sent as
   plain JSON arrays of objects (no base64). Light counts are small (typically 1-4)
   and the JSON overhead is negligible vs vertex data.

### Rust side: `runtimes/mini/src/executor.rs::parse_commands`

Uses `serde_json::Value` (loose/dynamic parsing) rather than strongly-typed
`#[derive(Deserialize)]` structs. Rationale: the wire format is cross-language and
evolving; loose parsing tolerates missing fields gracefully, logging a skip for
malformed commands rather than crashing the rAF loop. Every `parse_one` call returns
`Result<DrawCommand, String>`; errors are `eprintln!`'d and skipped.

Helper `parse_f32_buffer16` accepts both a base64 string (matrix via b64) and a
JSON array of 16 numbers (camera matrix can come as either). Same for `parse_f32_buffer9`.

---

## Known JSX limitation and bypass strategy

### The dual-renderer problem

`solid-three-fiber`'s `Canvas.tsx` component must live in the outer Solid tree
(rendered by the carbon-mini universal renderer) while its `children` are supposed
to render into the inner three-fiber renderer (a custom Solid reconciler that
maps JSX to `THREE.Object3D` mutations).

The problem: `vite-plugin-solid` configures a single global `moduleName` for the
JSX transform (e.g., `carbon-mini-runtime` for the outer renderer). Any JSX inside
`<Canvas>` children is compiled to the same renderer's `createComponent`/`createElement`
calls — there is no per-file override mechanism in the current babel-preset-solid
without a custom Rollup/Vite plugin that patches the transform per source file.

The `Canvas.tsx` implementation works around this by using an inner `createThreeFiberRenderer()`
(a custom Solid `createRenderer`) and calling `tfr.mount(() => props.children, scene)`
imperatively in `onMount`. This works for children that don't use JSX. But JSX like
`<mesh geometry={...} />` inside `<Canvas>` would still be compiled with the outer
renderer's `createElement`, not the three-fiber one.

### The bypass used in canvas-demo-r3f

`examples/canvas-demo-r3f/counter.tsx` avoids the JSX layer entirely:
- Constructs `THREE.Scene`, `THREE.PerspectiveCamera`, `THREE.Mesh` imperatively
- Uses `CarbonRenderer` and `CanvasSurfaceExecutor` directly
- Wires the rAF loop manually with `requestAnimationFrame(tick)`
- The canvas `onReady` callback connects the executor to the wgpu surface id

This proves the full GPU pipeline end-to-end without needing the JSX fix.
A spinning hot-pink (0xff66aa) `BoxGeometry` cube was confirmed rendering before
the previous agent was interrupted.

---

## Upgrade path for Phase 5

To make `<mesh geometry={box} material={std} />` JSX work end-to-end:

1. **Per-file babel transform**: write a Vite/Rollup plugin that scans imports
   and, for files that import from `solid-three-fiber`, overrides
   `babel-preset-solid`'s `moduleName` to `solid-three-fiber/renderer` (or
   whatever module exports the three-fiber `createElement`). This is the same
   pattern `@react-three/fiber` uses with its custom React reconciler.

2. **`createThreeFiberRenderer` completion**: the renderer in
   `packages/solid-three-fiber/src/renderer.ts` needs full intrinsic support for
   at minimum: `mesh`, `group`, `perspectiveCamera`, `ambientLight`,
   `directionalLight`, `boxGeometry`, `sphereGeometry`, `planeGeometry`,
   `meshBasicMaterial`, `meshStandardMaterial`, `meshPhongMaterial`.

3. **Prop reactivity**: each intrinsic's prop changes should call the THREE.js
   setter directly (e.g., `mesh.position.set(x, y, z)` on `position` prop change),
   not re-create the object. Solid's fine-grained reactivity makes this natural
   via `createEffect(() => { obj.prop = props.prop; })` per reactive prop.

4. **onFrame vs effect-based animation**: once JSX works, the `onFrame` prop on
   `<Canvas>` provides the correct hook for per-frame animation without needing
   imperative rAF management.

---

## Integration points for audio/image agents

### Texture upload hook (TODO, documented for Phase 5)

The `Material` enum in `material.rs` has a `map: Option<TextureId>` field threaded
through all three variants. The executor's `execute` method has a `// TODO Phase 5`
comment at the material bind-group creation step where it always falls back to the
default 1x1 white texture. The hookup point is:

```rust
// In CanvasExecutor::execute, inside the Mesh arm:
// Replace: bind default_tex.view
// With:    if let Some(tex_id) = m.material.map() {
//              if let Some(tex) = texture_cache.get(tex_id) { &tex.view }
//              else { &default_tex.view }
//          } else { &default_tex.view }
```

The texture upload API for the image agent would call:
```rust
pub fn upload_texture(id: u32, canvas_id: u32, rgba8: &[u8], w: u32, h: u32)
```
This creates a `wgpu::Texture` (RGBA8Unorm, TEXTURE_BINDING | COPY_DST), writes via
`queue.write_texture`, stores in the `CanvasExecutor`'s texture cache keyed by `id`.

### Audio agent

The audio agent does not interact with the GPU executor. Audio output goes through
`packages/carbon-audio/` which uses a platform-native audio callback thread. No
changes to `executor.rs` are needed.

---

## File inventory

| file | role | phase |
|------|------|-------|
| `runtimes/mini/src/executor.rs` | GPU command list orchestrator (1030 LOC) | 1.5delta |
| `runtimes/mini/src/gpu.rs` | Lazy GPU init, surface registry, `execute_commands_json` | 1 + 1.5delta |
| `runtimes/mini/src/material.rs` | Material enum, WGSL shaders, UBO write | 1.5alpha |
| `runtimes/mini/src/geometry.rs` | GeometryCache, GPU buffer upload/eviction | 1.5beta |
| `runtimes/mini/src/uniforms.rs` | FrameUniforms (camera+lights), MeshUniforms (transform, dynamic offset) | 1.5gamma |
| `runtimes/mini/src/main.rs` | `__carbon_canvas_execute_commands` host binding wiring, rAF impl | 1.5delta |
| `packages/carbon-three-renderer/src/canvas-executor.ts` | JS-side serializer + geometry cache | 1.5delta |
| `packages/solid-three-fiber/src/Canvas.tsx` | `setCanvasId` signal + effect bridge | 1.5delta |
| `examples/canvas-demo-r3f/counter.tsx` | End-to-end smoke test (imperative bypass of JSX) | 1.5delta |
| `docs/history/PHASE1_5_CONTRACTS.md` | Wire format + bind group layout contracts (locked) | 1.5alpha/beta/gamma/delta |
| `docs/history/PHASE1_5_BENCH.md` | Benchmark results | 1.5delta |
| `scripts/bench-phase1_5.ps1` | Benchmark driver | 1.5delta |
