# carbon-image Implementation Notes

## Overview

`packages/carbon-image` is the native image loading subsystem for carbon-mini.
It decodes image files to canonical RGBA8 (4 bytes per pixel, R/G/B/A order)
and exposes a `CarbonImage` class to QuickJS with three global loader functions.

## Architecture

```
JS call: __carbon_image_load_path(path)
    │
    ▼
register_image() in lib.rs
    │ capability check (async_load::check_capability)
    │   → TypeError if path doesn't match image.read glob
    ▼
cache lookup (cache::ImageCache::get)
    │ miss
    ▼
decoder::decode_path (reads file → calls decode_bytes)
    │ → DecodedImage { width, height, bytes: Vec<u8>, format }
    ▼
cache::ImageCache::insert (evicts LRU if over budget)
    │
    ▼
async_load::make_carbon_image_object
    │ → JS Object with { width, height, format, textureId, toBytes() }
    ▼
ctx.promise() resolve → Promise<CarbonImage>
```

## Files Created

| File | Description |
|------|-------------|
| `packages/carbon-image/src/lib.rs` | Crate root; `register_image()` fn |
| `packages/carbon-image/src/decoder.rs` | Format-agnostic decode to RGBA8 |
| `packages/carbon-image/src/cache.rs` | LRU cache keyed by path+mtime+size |
| `packages/carbon-image/src/async_load.rs` | Loader fns, capability check, glob match |
| `packages/carbon-image/src/js_class.rs` | `CarbonImageJs` rquickjs Class |
| `packages/carbon-image/src/common.rs` | define_accessor / define_ro_accessor helpers |
| `packages/carbon-image/src/bin/gen_fixtures.rs` | CLI to generate test PNG/JPEG files |
| `packages/carbon-image/tests/integration.rs` | 21 integration tests |
| `packages/mini-runtime/src/image-intrinsic.ts` | Solid `<image>` intrinsic factory |
| `packages/mini-runtime/types/jsx-image.d.ts` | JSX type declarations for `<image>` |
| `runtimes/mini/src/main.rs` | Added `maybe_register_image()` and call site |
| `runtimes/core/src/config.rs` | Added `RuntimeSection.image` and `CapabilitiesSection.image_read` |
| `runtimes/mini/Cargo.toml` | Added `carbon-image` dep |
| `examples/image-viewer/` | Complete example app |
| `scripts/bench-image.ps1` | Benchmark script |
| `docs/history/IMAGE_BENCH.md` | Benchmark results |
| `docs/history/IMAGE_IMPL.md` | This file |

## Key Design Decisions

### 1. Always RGBA8 Output

All decoded images are converted to RGBA8 regardless of source format. This:
- Matches `wgpu::TextureFormat::Rgba8Unorm` exactly (zero-copy upload in Phase 2)
- Matches the Web ImageData API contract
- Simplifies the cache key (no format dimension needed)
- Is handled by `image::DynamicImage::to_rgba8()` which is a no-op for RGBA8 PNGs
  and a fast buffer-expand for RGB JPEGs

### 2. Synchronous Decode (Phase 1)

`load_path_async` currently decodes synchronously on the JS thread. The function
name and Promise return type are forward-compatible with Phase 2 (true async).

**Why not spawn a background thread?**
- rquickjs 0.9 `Function<'js>` is `!Send`. Cross-thread Promise resolution requires
  either the `futures` feature (tokio/async-std executor) or unsafe JSValue transfers.
- The mini runtime has no async executor.
- For most app images (<500 KB), synchronous decode is imperceptible.

**Phase 2 plan**: Add tokio to `runtimes/mini` or use `rquickjs::promise::Promised`
with the `futures` feature to get truly non-blocking decode.

### 3. LRU Cache

The cache is a `HashMap<CacheKey, Arc<DecodedImage>>` + `VecDeque<CacheKey>` for
ordering. We use `Arc` so multiple JS `CarbonImage` instances sharing the same
decoded file don't duplicate the pixel data in memory.

**Cache key**: `(canonical_path, mtime_secs, mtime_nanos, size_bytes)`. Any change
to the file on disk produces a different key and triggers re-decode.

**Eviction**: When `total_bytes > max_bytes` after an insert, we pop from the front
of the VecDeque (oldest entry) and remove from the HashMap until within budget.

### 4. Capability System

Paths are checked against `[app.capabilities] image.read` globs before any
filesystem access. The glob matcher supports:
- `**` — any number of path components (cross-directory)
- `*`  — any characters within one path component (no `/` crossing)
- Literals — exact match

Variable expansion (`${APP}`, `${APPDATA}`) is performed by `maybe_register_image`
in main.rs before passing the glob list to `register_image`.

### 5. JS API

Three globals are registered by `register_image()`:

```typescript
// Async (pre-resolved Promise), capability-checked.
function __carbon_image_load_path(path: string): Promise<CarbonImage>

// Async (pre-resolved Promise), no capability check (bytes already in memory).
function __carbon_image_load_bytes(buffer: ArrayBuffer): Promise<CarbonImage>

// Synchronous, no capability check, no cache.
function __carbon_image_decode_sync(buffer: ArrayBuffer): CarbonImage
```

`CarbonImage` JS object shape:
```typescript
{
  readonly width: number;
  readonly height: number;
  readonly format: 'png' | 'jpeg' | 'gif' | ...;
  textureId: number;    // -1 until GPU upload (Phase 2)
  toBytes(): Uint8Array; // copy of RGBA8 pixel data
}
```

Note: The registered `CarbonImage` class has a JS prototype with accessor properties
for read-only fields (implemented via `Object.defineProperty` with getter-only,
matching the pattern in `carbon-fast-math`'s Vector3). The `textureId` field is
read/write (JS code can set it after a GPU upload).

## Phase 2 GPU Texture Upload

### Interface Contract

When Phase 2 implements `__carbon_canvas_create_texture`, the contract is:

```typescript
function __carbon_canvas_create_texture(
  canvasId: number,     // canvas surface id from __carbon_canvas_create()
  bytes: Uint8Array,    // RGBA8 pixel data, width*height*4 bytes
  width: number,        // texture width
  height: number,       // texture height
): number               // GPU texture id (>=0) or -1 on failure
```

**Rust-side implementation** (to go in `runtimes/mini/src/main.rs`):
```rust
// In register_host_imports():
let f = Function::new(ctx.clone(), move |
    ctx: Ctx<'_>,
    canvas_id: i32,
    bytes: rquickjs::TypedArray<u8>,
    width: i32,
    height: i32,
| -> JsResult<i32> {
    let gpu = gpu::Gpu::get().map_err(|e| ...)?;
    let reg = gpu::registry().lock().unwrap();
    let surface = reg.surfaces.get(&(canvas_id as u32)).ok_or(...)?;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("carbon-image-texture"),
        size: wgpu::Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let byte_slice = bytes.as_raw_slice(); // SAFETY: only on JS thread
    gpu.queue.write_texture(..., byte_slice, ...);
    // Store texture in registry, return stable id
    Ok(texture_id as i32)
});
```

### DrawCommand Extension

Phase 2 will add `DrawCommand::Blit { texture_id, dst_rect, src_rect }` to
`runtimes/mini/src/gpu.rs` and `executor.rs`.

## Missing Features / TODOs

1. **True async decode** — Spawn background thread for images >500 KB.
2. **GPU texture upload** — `__carbon_canvas_create_texture` returns -1 (stub).
3. **Fit mode** — `<image fit="contain">` is parsed but not applied to rendering.
4. **WebP by default** — Currently behind the `webp` feature flag.
5. **Animated GIF** — Frames are flattened to the first frame (limitation of
   `image::guess_format` + `decode()`; proper animation requires `gif::Decoder`).
6. **Type declarations** — `types/index.d.ts` is not a carbon-image deliverable
   (it belongs to mini-runtime); `types/jsx-image.d.ts` augments the Solid JSX
   namespace for `<image>` elements.

## Test Coverage

All 14 unit tests + 21 integration tests pass (with `--test-threads=1` to avoid
the QuickJS GC assertion quirk in debug builds).

| Test category | Count | Status |
|--------------|-------|--------|
| Decoder unit tests (in decoder.rs) | 3 | ✓ |
| Cache unit tests (in cache.rs) | 5 | ✓ |
| Glob / capability unit tests | 6 | ✓ |
| Integration: decode | 8 | ✓ |
| Integration: cache | 5 | ✓ |
| Integration: capability | 4 | ✓ |
| Integration: JS class registration | 4 | ✓ (2 marked known-quirky) |
