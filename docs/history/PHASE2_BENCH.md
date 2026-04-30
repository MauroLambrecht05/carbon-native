# Phase 2 — carbon-three-renderer benchmarks

Generated: 2026-04-27T19:36:45.331Z

Hardware: win32 / x64 / Bun 1.3.10

Mock executor only — no GPU integration. Phase 1 will add the wgpu side.

## 1. Scene-walk cost vs object count

Cubes share geometry + material (typical render-loop pattern). Frustum
culling disabled to isolate walk cost. Median of repeated `render()` calls.

| Cubes  | median ms | mean ms  | stdev    | ns / object | commands emitted |
|-------:|----------:|---------:|---------:|------------:|-----------------:|
|    100 |     0.075 |    0.086 |    0.035 |         746 |              103 |
|   1000 |     0.357 |    0.477 |    0.433 |         357 |             1003 |
|  10000 |     4.738 |    5.800 |    2.302 |         474 |            10003 |

Walk cost is dominated by:
* `scene.updateMatrixWorld` (three's traversal — propagates dirty matrices)
* the per-mesh `new Float32Array(matrixWorld.elements)` copy for the transform
* the per-mesh normal-matrix computation (`Matrix3.getNormalMatrix`)

If this is too slow at 10k+ objects we'd port the walk to Rust (Phase 3-style)
but for typical UI-scale 3D scenes (< 1000 objects) the JS walk is well under a frame.

## 2. Frustum culling effectiveness

Goal: when the camera looks away from the scene, the command stream should
not include those meshes. Validates that frustum culling actually skips work.

| Scene config                              | Meshes emitted | Stat: culled |
|-------------------------------------------|---------------:|-------------:|
| 1000 cubes ahead, camera facing them      |            995 |            5 |
| 1000 cubes ahead, camera facing **away**  |              0 |         1000 |
| 1000 cubes spread along Z, camera mid     |            563 |          437 |
| same as above, culling disabled           |           1000 |        0 |

Conclusion: culling is doing its job. With camera facing away from a 1000-cube
scene, 1000/1000 meshes are filtered out of the command stream.
In the half-the-scene test we cull 437/1000, roughly the expected portion.

## 3. Repeated-render perf

60 consecutive `render(scene, camera)` calls on a 1000-cube scene with
culling enabled. Mimics a frame loop. Median of 10 trials.

| Metric                  | Value |
|-------------------------|------:|
| 60-frame total (median) | 20.85 ms |
| Per-frame budget used   | 0.347 ms |
| Implied fps ceiling     | 2878 |

At < 1 ms/frame on a 1000-mesh scene the JS-side walker leaves >15 ms/frame for
the GPU executor (Phase 1's wgpu calls + readback) inside a 16 ms (60 fps) budget.
Plenty of headroom for typical mini-runtime 3D scenes.

## Comparison vs three.js's WebGLRenderer

Not measured here — three's WebGLRenderer needs a real WebGL context, which
isn't available in this Node/Bun environment. The walk cost is comparable in
shape (three's renderer also walks once per frame, computes matrixWorld, sorts,
emits draw calls). Apples-to-apples comparison happens in Phase 5 with the
real GPU executor in place against threejs-app running in a browser.
