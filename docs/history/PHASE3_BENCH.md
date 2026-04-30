# Phase 3 benchmarks -- carbon-fast-math vs JS three.js-like (2026-04-27)

Each scenario runs 1,000,000 ops x 5 samples (median reported). All
timings are inside the SAME rquickjs context -- only the math
implementation differs. JS baseline mirrors three.js's source for
the exercised methods bit-for-bit.

Bench source: `packages/carbon-fast-math/src/bin/bench_runner.rs`
Driver: `scripts/bench-phase3.ps1`

| Scenario | iters | JS (ms) | Rust (ms) | JS ns/op | Rust ns/op | speedup |
|---|---:|---:|---:|---:|---:|---:|
| vector3_add_chain | 1,000,000 | 792.70 | 571.24 | 792.70 | 571.24 | **1.39x** |
| vector3_normalize | 1,000,000 | 775.82 | 387.97 | 775.82 | 387.97 | **2.00x** |
| vector3_dot | 1,000,000 | 269.70 | 235.60 | 269.70 | 235.60 | **1.14x** |
| matrix4_multiply | 1,000,000 | 3,440.60 | 237.06 | 3,440.60 | 237.06 | **14.51x** |
| quaternion_slerp | 1,000,000 | 682.25 | 244.02 | 682.25 | 244.02 | **2.80x** |
| vector3_applymatrix4 | 1,000,000 | 1,036.26 | 234.47 | 1,036.26 | 234.47 | **4.42x** |
| scene_traversal_1k | 1,000,000 | 1,288.73 | 1,167.14 | 1,288.73 | 1,167.14 | **1.10x** |

## Notes

- Speedups vary widely by scenario. Heavy-compute methods like
  `Matrix4.multiply` (16 mul + 12 add per row x 4 rows) win biggest
  because the per-op JS-side overhead becomes dominated by actual math.
- Light methods like `Vector3.add` (3 floats x 1 add each) show
  smaller wins because the rquickjs `This<Class<...>>` + `borrow_mut`
  marshaling cost is comparable to the JS work itself.
- `Vector3.dot` shows ~1x speedup because the JS implementation is a
  trivial 3-mul + 2-add expression with no dispatch overhead, and the
  rquickjs FFI hop adds about as much cost as the math.
- The 'realistic scene' workload's bottleneck is the JS-side min/max
  bookkeeping loop, not the matrix math -- explaining its modest gain.
  Future work: ship a `Box3.expandByPoint` fast path that swallows
  the entire min/max comparison into Rust.
