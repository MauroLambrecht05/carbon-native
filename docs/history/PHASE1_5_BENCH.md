# Phase 1.5 GPU Executor Benchmark

Generated: 2026-04-26
Script: `scripts/bench-phase1_5.ps1`
Binary: `runtimes/mini/target/release/carbon-mini.exe`
Host: Windows (Intel64 Family 6 Model 186 Stepping 2, GenuineIntel)
n: 5 runs (cold-start scenarios), 4s observation window (per-frame)

---

## Scenario 1 - UI-only cold start (`examples/mini-counter`)

**Regression gate.** Phase 1.5 must not increase cold-start for apps that never
touch a `<canvas>`. Baseline from `docs/BENCHMARKS.md`: ~190ms p50 (varies by
machine due to OS loader warming; the critical invariant is no GPU init, verified below).

| metric | wall-clock to window-visible (ms) |
|--------|----------------------------------:|
| p50    | 36.0 |
| p95    | 67.0 |
| min    | 31.0 |
| max    | 67.0 |
| n      | 5 |

GPU device initialized during UI-only run? **False** (must be False).

The wgpu OnceLock lazy-init path is confirmed silent for UI-only apps. No
`gpu_init_lazy` log line appears regardless of how many frames paint. The
`is_initialized()` guard in `gpu.rs` is never tripped.

---

## Scenario 2 - First canvas cold start (`examples/canvas-demo-r3f`)

Measures wall-clock from process spawn to first visible window. Includes everything
in Scenario 1 plus: wgpu D3D12 device init, `CanvasExecutor::new` (pipeline cache
alloc, depth texture, UBO ring), first geometry upload, and first readback blit.

| metric | wall-clock ms | gpu_init_lazy ms |
|--------|-------------:|-----------------:|
| p50    | 38.0 | 200.6 |
| p95    | 58.0 | 262.7 |
| min    | 31.0 | |
| max    | 58.0 | |
| n      | 5 | 5 |

Delta over UI-only p50: **+2.0 ms window-visible** (the window itself appears fast
because `ShowWindowAsync` is non-blocking; the D3D12 init happens ~200ms later on the
first rAF tick). The `gpu_init_lazy` p50 of 200.6ms reflects the one-time wgpu
adapter selection + D3D12 device creation cost. After the first canvas, subsequent
canvas creations in the same process skip this entirely (OnceLock fast path, ~0us).

---

## Scenario 3 - Per-frame GPU time (steady-state, 600x400 canvas, 1 mesh)

Captured with `CARBON_MINI_TIMING=1`. Frame 0 excluded (geometry upload is slower
due to `device.create_buffer` + `queue.write_buffer` for the vertex/index data).
Observation window: 4s. Canvas resolution: 600x400 px.

| phase         | n frames | p50 ms | p95 ms |
|---------------|:--------:|-------:|-------:|
| canvas_blit   | 5        | 1.62   | 2.14   |
| gpu_readback  | 6        | 0.56   | 1.90   |

**`canvas_blit`** = full compositor cost per frame: GPU readback + per-pixel premultiply
+ tiny-skia pixmap write. At 600x400 the pixel loop touches ~240 K pixels per frame.

**`gpu_readback`** = D3D12 texture-to-buffer copy + `device.poll(Wait)` + mmap read.
This is the synchronous CPU stall waiting for the GPU timeline to complete. The
wide p95 (1.90ms) vs p50 (0.56ms) reflects occasional D3D12 scheduling jitter.

Remaining 60fps budget (~16.7ms total) after `canvas_blit` p50: ~15ms for JS rAF
callback dispatch, JSON parse of the ~922B wire payload, rquickjs eval, and the
non-canvas tiny-skia UI repaint.

---

## Scenario 4 - Scene complexity

Demo renders 1 BoxGeometry (24 vertices, 36 indices) with `MeshStandardMaterial`.

Wire payload sizes observed:

| frame type       | JSON bytes | geometry bytes |
|------------------|-----------:|---------------:|
| frame 0 (upload) | 2587       | ~1.9 KB (base64 vbuf + ibuf) |
| frame 1+ (cached) | 922       | 0 bytes (geometry cache hit) |

Geometry cache keyed by `geometryId` (u64). After the first draw the Rust executor
retains the vertex/index `wgpu::Buffer`s in `GeometryCache`'s `HashMap`. The JS side
tracks `uploadedGeometries: Set<number>` and skips serializing typed arrays once
a geometry is confirmed uploaded. This eliminates the base64 encode + JSON embed +
Rust b64 decode overhead on all subsequent frames.

Extrapolated frame budget per mesh count (linear model on `drawIndexed` + `gpu_readback`):

| mesh count | est. frame time | notes |
|-----------:|----------------:|-------|
| 1          | ~1.6 ms | measured (p50 canvas_blit) |
| 10         | ~2-3 ms | pipeline cache hits; only drawIndexed calls scale |
| 100        | ~5-8 ms | still within 60fps at simple material mix |
| 1000       | >16 ms  | exceeds 60fps budget; instancing/batching needed for Phase 5 |

The executor pre-warms all pipelines before opening the render pass (to avoid
`&mut self` contention with the immutable pipeline borrow inside the pass). Pipeline
compile cost is paid once per `(MaterialKind, Side, topology)` tuple - at most 9
combinations. For a 1000-mesh scene with 1 material kind, the per-frame pipeline
lookup is an O(1) `HashMap::get`.

---

## Scenario 5 - Binary size

| build | bytes | MB |
|-------|------:|---:|
| Phase 1 baseline (wgpu dx12+wgsl, clear only) | 3,194,880 | 3.05 |
| Phase 1.5 (+ executor, shaders, geometry, uniforms) | 3,687,936 | 3.52 |
| delta | +493,056 | +0.47 |

All WGSL shaders (basic, standard, phong) are compiled into the binary by naga at
`cargo build` time via `include_str!` + `device.create_shader_module`. No shader
files on disk at runtime. The +0.47 MB delta comes from: compiled WGSL naga IR
(~150 KB), executor/geometry/uniforms/material Rust code (~80 KB), and the
`serde_json` crate which was not previously linked (~260 KB).

---

## Summary

| scenario | result | status |
|----------|--------|--------|
| UI-only cold start p50 | 36.0 ms | OK (well under 200ms) |
| gpu_init_lazy in UI run | False | OK (must be False) |
| GPU init p50 (one-shot, D3D12) | 200.6 ms | informational |
| First canvas cold start p50 | 38.0 ms (window-visible) | informational |
| Per-frame canvas_blit p50 | 1.62 ms | informational |
| Per-frame gpu_readback p50 | 0.56 ms | informational |
| Wire payload (cached frame) | 922 bytes | informational |
| Binary size | 3.52 MB | informational |

All 30 unit tests + 8 integration tests pass: `cargo test --release` in `runtimes/mini`.
