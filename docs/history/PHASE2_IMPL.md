# Phase 2 — carbon-three-renderer implementation notes

This document covers the design decisions made while building
`packages/carbon-three-renderer/`. Read alongside `INTEGRATION.md` (the
contract with Phase 1) and the package-level `README.md` (the user-facing
API + scope).

## Architecture at a glance

```
   user code
   ─────────
   const renderer = new CarbonRenderer({ canvas, executor });
   renderer.render(scene, camera);
                 │
                 ▼
   ┌──────────────────────────────────┐
   │  CarbonRenderer.render()         │   JS-side, runs in QuickJS / Bun
   │   1. updateMatrixWorld(scene)    │
   │   2. compute view/projection     │
   │   3. emit clear / setCamera /    │
   │      setLights commands          │
   │   4. walk(scene)  ← recursive    │
   │      → emitMesh / emitLine / …   │
   │   5. executor.execute(commands)  │
   └──────────────────────────────────┘
                 │
                 ▼
   CommandExecutor   ── mock in tests, GPU-backed in prod (Phase 1)
```

The renderer is a pure walker: it produces commands and hands them off.
It owns no GPU resources, no buffers, no caches that survive across
`render()` calls. Caching that *does* persist (geometry ids, texture
ids) lives in module-level `WeakMap`s so it's automatically GC-tracked.

## Decision log

### JS-side walk vs Rust-side walk

GPU_PLAN.md specifically left this open ("if JS-side is fast enough,
the Rust side becomes just the executor"). The Phase 2 benches show JS
is fast enough:

| Scene size  | Per-render cost | Per-object cost |
|-------------|-----------------|-----------------|
| 100 cubes   | ~0.08 ms        | ~750 ns         |
| 1000 cubes  | ~0.36 ms        | ~360 ns         |
| 10000 cubes | ~4.7 ms         | ~470 ns         |

For the realistic mini-runtime workload (UI-scale 3D, ~100s of objects),
the walk is ~80 µs. Even at 10k objects it's well under a 16ms frame.
Porting to Rust would shave ms but introduces a JS↔Rust hop *per
object*, which would dominate at small scene sizes — exactly where
mini-runtime apps live.

Decision: JS-side walk. Phase 3's `Vector3`/`Matrix4` Rust-port (which
is happening anyway) will lift the per-object math into native code
without changing this package, so we win twice.

### Why a frame-context object pool

`render()` runs every frame. Allocating a fresh `Vector3`, `Matrix4`,
`Frustum`, etc. per call would flood QuickJS's GC. We allocate them
once on the renderer instance (`FrameContext`) and `.copy()` /
`.set()` into them per-frame. Same pattern three's WebGLRenderer uses
internally.

The `commands` array is also reused — we `commands.length = 0` at the
start of each frame instead of `commands = []`. The mock executor
takes a `slice()` snapshot when it cares about history.

### Pre-computed normal matrices

The mesh command carries a 3x3 normal matrix (inverse-transpose of the
upper-3x3 of the world matrix) alongside the 4x4 world transform. This
costs the JS side ~one `Matrix3.getNormalMatrix` call per mesh per
frame, and saves the GPU side from doing the same computation in
shader space (or doing 3 inverse + transpose in the host code per mesh
upload). 9 floats per mesh is cheap on the wire.

The trade is real but small: if the user mutates a mesh's transform
after `render()` is called, the normal matrix would need recomputing.
Standard three convention solves this — `render()` has full ownership
of the frame, no concurrent mutations.

### Geometry & texture caching keys

Stable ids per geometry/texture are essential so the executor can
amortize GPU uploads across frames. Two options were considered:

1. **Mutate the three object** — add `__carbon_geom_id` to
   `BufferGeometry`. Cheap, fast lookup, but changes user objects.
2. **WeakMap on the JS side** — `WeakMap<BufferGeometry, number>`.
   Slightly more lookup overhead, but doesn't pollute three's objects
   and gets GC'd correctly.

Picked (2). The WeakMap lookup is ~50 ns per mesh — a rounding error
relative to the matrix copies.

### Texture pixel extraction

`THREE.DataTexture` exposes `.image.data` as a Uint8Array — we ship
those bytes directly the first time the texture id is seen, and
`pixels: null` thereafter. `THREE.Texture` with an HTMLImageElement
source has no direct pixel access without a canvas readback; we
defer that to the Phase 1 executor (it can leverage the offscreen
texture pipeline it already needs for the GPU surface).

The `uploadedTextures` set is **per-frame** in this package, but the
real GPU executor will hold a per-canvas LRU. The first-frame upload
contains pixels; subsequent frames in this package always set
`pixels: null` because the executor (in real life) has already cached
them. The mock executor in tests doesn't actually cache, but the
"only ship pixels once" behavior is verified at the renderer level.

### Sprite handling

Three's `Sprite` is conceptually a billboarded textured quad. We don't
emit a separate `sprite` command type — we expand the sprite into a
`mesh` command pointing at a shared unit-quad geometry (sentinel id
`-1`). Phase 1 can recognize the sentinel id and route to a
billboard-aware shader, OR treat it as a normal mesh. Either is OK.

Rationale: keeping the command set small (5 distinct shapes vs 6) is
worth more than the small loss of "sprites should billboard". The
billboard rotation is a single matrix, the executor can do it.

### Multi-material meshes

Three lets a `Mesh` carry a `Material[]`, with the geometry split into
groups (`geometry.groups`). Each group is rendered with a different
material. The walker currently emits one mesh command using
`material[0]` and ignores groups. Documented as a Phase 2 limitation.

To fix later: emit one mesh command per group (3-line change in
`emitMesh`). Decided not to do it now because (a) almost nobody uses
multi-material meshes in mini-runtime scenarios and (b) the test
matrix grows.

### Light handling: separate command vs per-mesh

We emit lights once via `setLights`, before any meshes. The executor
uploads them once to a uniform buffer that all subsequent draws
reference. Alternative — emit lights per-mesh — would be 100x to 1000x
the bytes-on-the-wire and bloat the command list.

Per-mesh-light still works for stuff like "this mesh's emissive
shouldn't be affected by the directional light" — that's a material-
level decision (set `emissive` on the material, suppress lighting per
material type). The single-`setLights` command suffices.

### Frustum culling

Done via `THREE.Frustum.intersectsSphere`. We use the geometry's
bounding sphere (cached on first encounter via
`computeBoundingSphere()`), transform it into world space without
allocating, and test. Three's WebGLRenderer does the same.

Sprites and other geometry-less objects test their world position
against a tiny placeholder sphere (radius 0.5). Good enough — sprites
that have a custom scale will pass the test trivially.

The renderer-level `enableFrustumCulling` flag exists for benchmarks
(verifies culling actually saves work) and for users who do their own
culling externally.

## Test coverage

29 tests in two files:

* **`renderer.test.ts`** — 28 unit tests covering header commands,
  mesh emission, transform propagation, normal matrix correctness,
  material translation (Basic/Standard/Phong/Shader fallback), texture
  caching, light aggregation (Ambient/Directional/Point), invisibility,
  frustum culling, lines & points, repeated renders.
* **`snapshot.test.ts`** — one golden-fixture test against
  `test/fixtures/snapshot-scene.json`. The fixture rounds floats and
  truncates typed-array contents (constructor + length + first/last 4
  elements) for human-readable diffs in code review.

The snapshot test verifies the *structure* of the command stream
(types, ordering, material kinds, transform/normal-matrix shapes,
which lights survived) without coupling to specific float values. To
intentionally regenerate after a schema change:

```sh
bun run test/snapshot.regen.ts
```

## Bench numbers

See `docs/history/PHASE2_BENCH.md` for the latest run. Headline:

* 100 cubes: ~0.08 ms / frame (mock executor)
* 1000 cubes: ~0.36 ms / frame
* 10000 cubes: ~4.7 ms / frame
* 1000-cube 60-frame loop: ~20 ms (0.34 ms/frame)
* Frustum culling: cube grid behind camera → 0 of 1000 emitted ✓

## File map

```
packages/carbon-three-renderer/
├── package.json                     ← workspace metadata
├── tsconfig.json                    ← strict, bundler resolution
├── README.md                        ← user-facing
├── INTEGRATION.md                   ← Phase 1 contract
├── src/
│   ├── index.ts                     ← public exports
│   ├── types.ts                     ← DrawCommand schema (the wire format)
│   ├── renderer.ts                  ← CarbonRenderer + scene walk + emitters
│   └── mock-executor.ts             ← test harness CommandExecutor
└── test/
    ├── renderer.test.ts             ← unit tests
    ├── snapshot.test.ts             ← golden-fixture test
    ├── snapshot.regen.ts            ← regenerate fixture after schema change
    └── fixtures/
        ├── snapshot-scene.ts        ← canonical scene + frame-normalizer
        └── snapshot-scene.json      ← committed golden fixture
scripts/
├── bench-phase2.ts                  ← JS-side bench (the actual work)
└── bench-phase2.ps1                 ← PS wrapper, matches repo bench style
docs/
├── PHASE2_BENCH.md                  ← bench output (regenerated by bench-phase2)
└── PHASE2_IMPL.md                   ← this document
```

## Hand-off to Phase 1

Phase 1 needs to:
1. Implement `CommandExecutor` as a wrapper around
   `__carbon_canvas_execute_commands(canvasId, ptr, len)`.
2. Decide a wire format (binary or JSON) — see `INTEGRATION.md` §
   "Wire format".
3. Map each command type to wgpu calls — see `INTEGRATION.md` § "Mapping
   each command type to wgpu".

Nothing in this package's source should need to change for that
integration. The point of using a `CommandExecutor` interface is that
Phase 1 is a single new file (`canvas-executor.ts`) plus a Rust-side
implementation behind a host import. Phase 2 stays untouched.
