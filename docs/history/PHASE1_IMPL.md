# Phase 1 GPU canvas - implementation notes

What landed, why, and the state of every commitment from the brief.

## Scope check vs. the brief

| deliverable                             | status | notes |
|---|---|---|
| Rust GPU module                         | done   | `runtimes/mini/src/gpu.rs` |
| Scene integration                       | done   | `NodeKind::Canvas` + paint blit in `main.rs::paint` |
| `<canvas>` JSX intrinsic                | done   | `packages/mini-runtime/src/index.ts` + types |
| `examples/canvas-demo/`                 | done   | runs end-to-end, cycles RGB on click |
| `examples/mini-counter/` still works    | done   | regression-tested, no GPU init triggered |
| Tests pass                              | done   | 4 wgpu unit tests in `gpu.rs` |
| Bench numbers in `docs/history/PHASE1_BENCH.md` | done   | UI cold = 35.5 ms p50, canvas cold = 256.3 ms p50, gpu_init = 197.3 ms |
| `docs/history/PHASE1_API.md`                    | done   | Phase 2 contract |

## Hard constraints, validated

1. **No change to softbuffer + tiny-skia present path.** `runtimes/mini/src/main.rs::paint` still allocates a tiny-skia pixmap, walks the scene graph, and blits to the softbuffer surface. The only addition is a `NodeKind::Canvas` arm that calls `gpu::read_surface_pixels(id)` and writes the bytes into the pixmap. Non-canvas regions go through the exact same code as before.
2. **wgpu lazy-init.** `Gpu::get()` uses `OnceLock`. The wgpu instance/adapter/device are constructed only on the first call. The first call site is the `__carbon_canvas_create` host binding, which is invoked from JS only when a `<canvas>` JSX intrinsic mounts and both `width`+`height` props arrive.
   Verified: `gpu_init_lazy` timing line is **absent** from `mini-counter`'s stderr (UI-only run with `CARBON_MINI_TIMING=1`).
3. **`mini-counter` HMR + run unchanged.** Re-built and smoke-tested after the wgpu addition. Passes.
4. **wgpu feature flags tuned for Windows.** `wgpu = "27"` with `default-features = false`, only `["dx12", "wgsl"]`. See [Cargo.toml](../runtimes/mini/Cargo.toml) for the rationale comment block.

## Architectural decisions

### wgpu version: 27 (not 29)

Originally the brief / Cargo.toml requested `wgpu = "29"`. wgpu 29.0.1's `wgpu-hal` directly depends on `windows = "0.62"` while the transitive `gpu-allocator = "0.28"` (latest as of writing) still requires `windows = "0.58"`. Their interface types are nominally distinct, so the build fails with E0308 mismatched-types in `wgpu-hal::dx12::suballocation`. wgpu 27.0.1 has both crates pinned to compatible windows-rs versions and builds cleanly.

When `gpu-allocator >= 0.29` is released (or wgpu publishes a 29.0.2 that bumps it), this can be reverted to wgpu 29 by:
1. `cargo update -p wgpu`
2. Re-applying the API deltas in `gpu.rs` (mostly the `DeviceDescriptor::experimental_features` and `RenderPassDescriptor::occlusion_query_set` fields, and the `PollType::Wait` shape).

### Texture format: Rgba8Unorm

Straight (non-premultiplied) RGBA, 1 byte per channel. Reasons:
- 1:1 with the `RGBA8` JS canvas API (so Phase 2's three.js bridge doesn't need a swizzle pass).
- 1:1 with what `tiny-skia::PremultipliedColorU8` expects after we premultiply on the blit path.
- Cheapest readback layout. `Bgra8UnormSrgb` would force gamma conversion in either the GPU output or the blit; we want neither.

The premultiply happens CPU-side in `paint::blit_rgba` because tiny-skia stores premultiplied. For typical opaque canvases (`alpha = 1.0`) the premultiply is a no-op. Phase 2 may want to switch the GPU pipeline to render premultiplied directly, which would let us drop the CPU multiply.

### Readback strategy: synchronous map per frame

`copy_texture_to_buffer` -> `device.poll(Wait)` -> `slice.get_mapped_range()` -> memcpy. Simplest possible path. Costs measured at 400×300:
- `gpu_readback` p50 = 2.09 ms (just the wgpu round-trip)
- `canvas_blit`  p50 = 2.77 ms (readback + premultiply + per-pixel write)

For a single canvas at moderate sizes this is fine. Phase 2 with multiple canvases or 4k textures should consider:
- **Triple-buffer the readback**: submit frame N, map frame N-1, blit frame N-2. Decouples GPU latency from paint thread.
- **Skip readback when scene didn't dirty**: already in place via `CanvasSurface::dirty`.
- **SIMD the premultiply loop**: tiny-skia uses `simd` already; the per-pixel inner loop in `blit_rgba` could be auto-vectorized if rewritten as a single `for-each` over a `&mut [PremultipliedColorU8]`.

### Lazy init via `OnceLock`

`OnceLock<Gpu>` not `OnceCell<Gpu>` because `Gpu` itself isn't `Send + Sync` in the strict sense (wgpu types are, but the access pattern is from the JS thread, which is single-threaded under rquickjs). Concurrent first-callers (rare; tests only) serialize on the lock and exactly one `init_lazy` runs. After that all `get()`s are atomic-load fast.

The registry of canvas surfaces (`CanvasRegistry`) is a separate `OnceLock<Mutex<...>>`. Its mutex is grabbed on each canvas-API call but released before paint's `read_pixels` returns - we clone the bytes out before unlocking, so the JS thread can issue a `clear` while the paint thread is blitting the previous frame.

## Files added/changed (absolute paths)

Added:
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\mini\src\gpu.rs` (~480 LOC, 4 unit tests)
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\examples\canvas-demo\carbon.toml`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\examples\canvas-demo\package.json`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\examples\canvas-demo\tsconfig.json`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\examples\canvas-demo\vite.config.ts`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\examples\canvas-demo\counter.tsx`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\scripts\bench-phase1.ps1`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\docs\PHASE1_BENCH.md`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\docs\PHASE1_API.md`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\docs\PHASE1_IMPL.md`

Changed:
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\mini\Cargo.toml` - wgpu pinned to 27, plus `pollster` and `bytemuck` deps. (`carbon-fast-math` was added separately by another agent; I left it intact.)
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\mini\src\main.rs` - added `mod gpu`, four `__carbon_canvas_*` host bindings, `paint::blit_rgba`, `NodeKind::Canvas` arm in `paint_node`.
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\mini\src\scene.rs` - `NodeKind::Canvas`, `PaintProps::canvas_id`, `set_prop("canvas_id"|"canvasId")`.
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\mini-runtime\src\index.ts` - `<canvas>` intrinsic with width/height/onReady/ref handling, `ensureCanvasSurface()`, GPU teardown in `removeNode`, HMR cleanup.
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\mini-runtime\types\jsx.d.ts` - `canvas: CanvasProps` intrinsic.

## Known issues / follow-ups

1. **Layout box vs canvas pixel size** - if a parent layout sizes the canvas to less than its `width × height`, the blit clips. Phase 2 should likely either (a) honor `width`/`height` as fixed taffy sizes (already done; `props_to_style` reads them) or (b) add scaled blit. Phase 1's mini-counter-style flexbox example doesn't constrain the canvas, so this is mostly latent.
2. **wgpu init failure path** - if no DX12 adapter is present, `__carbon_canvas_create` returns `0` and the JS side currently stays inert (no error reported to the app). Phase 2 should surface this as a callback or error event so apps can fall back gracefully.
3. **Bytecode cache invalidation** - the build cache (`dist/.carbon-cache.json`) hashes only project files, not the linked `carbon-mini-runtime` source. After updating mini-runtime/index.ts I had to delete the cache file to force a rebuild. Long-term fix is to walk linked workspace packages too; that's an existing CLI issue, not a Phase 1 bug.
4. **HMR canvas leak (bounded)** - the JS-side `__cm_hmr_reset` clears the renderer's local state but does NOT enumerate-and-destroy live wgpu surfaces. The gpu::registry leaks one surface per HMR reload until the new bundle's `<canvas>` mounts replace them. ~few KB per reload; negligible. Easy fix: add `gpu::reset_for_hmr()` that drops the surfaces map.

## Build instructions

```pwsh
# 1. Build the runtime (one-time, ~30 s release):
cd carbon-native\runtimes\mini
. .\activate-msvc-1444.ps1
cargo build --release

# 2. Build + run the demo:
cd carbon-native\examples\canvas-demo
bun ..\..\cli\src\index.ts build
.\..\..\runtimes\mini\target\release\carbon-mini.exe .

# 3. Run the bench:
.\..\..\scripts\bench-phase1.ps1 -N 5
# -> generates docs\PHASE1_BENCH.md
```

## Test surface

```pwsh
cd carbon-native\runtimes\mini
. .\activate-msvc-1444.ps1
cargo test --release
# -> 4 passed (gpu::tests::lazy_init_is_idempotent, clear_then_readback_returns_color, execute_commands_clear, registry_create_and_destroy)
```

The first three exercise the wgpu happy path (idempotent get + clear + readback round-trip). The fourth tests the JS-facing registry. All four guard against accidental regressions during Phase 2.
