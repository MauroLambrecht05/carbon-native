# GPU + custom three.js renderer plan

Goal: render a complex three.js scene in mini (no webview, no DOM) with
performance close to a browser. Architecture is "native plugin" — each
capability ships as a Rust module that's slotted in through clean
interfaces.

## Five phases

### Phase 1 — GPU canvas foundation in mini *(current)*
- `wgpu` added to `runtimes/mini/Cargo.toml`, **lazy-init** (only when
  the first `<canvas>` is created) — UI-only apps pay 0ms cold-start hit.
- `<canvas>` Solid intrinsic added to `packages/mini-runtime/src/index.ts`.
- wgpu renders to an **offscreen texture**; we read it back per frame and
  tiny-skia composites into the existing softbuffer present path.
  **No change to the existing UI render path.**
- Minimal JS API on the canvas to draw something (clear, draw triangle)
  so we can prove the path end-to-end.
- New example `examples/canvas-demo/` — a Solid app that uses `<canvas>`
  to clear a region red.
- Benchmarks: cold start (UI-only — unchanged), cold start + first
  canvas creation, per-frame composition cost, binary size delta.

### Phase 2 — Custom three.js renderer
Ship a `packages/carbon-three-renderer/` Rust + JS module:
- JS side: a `THREE.WebGLRenderer`/`WebGPURenderer`-shaped object that
  apps construct. Implements `render(scene, camera)`, `setSize`, etc.
- Rust side: walks the three.js scene tree (Mesh, Group, Light, Camera),
  emits wgpu draw calls. Supports basic geometries (Box, Sphere, Plane,
  custom BufferGeometry), basic materials (Basic, Standard, Phong),
  lights (Ambient, Directional, Point), perspective + orthographic
  cameras, basic transforms.
- **Drops** custom shaders (`ShaderMaterial`), post-processing, compute
  shaders. These ship as separate native plugins in a follow-up.
- Tests: unit tests for the scene-graph walk, snapshot tests against a
  reference image for known scenes.

### Phase 3 — QuickJS-wide perf
Optimize JS hot paths via Rust replacements + build-time import rewriting.
Not just GPU/three.js — broad QuickJS perf:
- `Vector3`, `Matrix4`, `Quaternion`, `Box3`, `Frustum`, `Color` from three
- Hot pure functions worth measuring: `Math.sin/cos/sqrt` are already
  native, but `Array.prototype.map/filter/reduce` are JS in QuickJS;
  same for `JSON.parse` on big payloads
- A Vite plugin (`packages/carbon-fast-import/`) rewrites
  `import { Vector3 } from 'three'` → `import { Vector3 } from
  'carbon-fast-math'` at build time
- Benchmarks: JS-side compute (ray-march loop, scene traversal,
  matrix multiplication, JSON parse) before/after

### Phase 4 — Solid bridge for three.js
mini runs Solid universal mode, not React. To make three.js apps feel
JSX-native:
- Either port a slice of `@react-three/fiber` to Solid (call it
  `solid-three-fiber`)
- Or write JSX intrinsics that wrap three.js (`<mesh>`, `<group>`,
  `<perspectiveCamera>`, …) — Solid creates the three.js objects and
  reactively updates props
- Decision deferred until Phase 2 lands so we can scope based on what
  the renderer surfaces

### Phase 5 — Port `threejs-app`
- Switch to mini backend
- Rewrite source from React + r3f → Solid + Phase 4 bridge + Phase 2 renderer
- Or, simpler: vanilla three.js (no JSX), hand-written render loop
- Apply Phase 3 optimizations
- Final benchmark: this complex scene running on mini vs the same scene
  in a browser

## Compositing approach (locked in)

```
tao window
   │
softbuffer (CPU framebuffer)  ←  unchanged
   │
   └─ tiny-skia rasterizes Solid scene tree
        │
        ├─ for non-canvas regions: paint normally
        └─ for canvas regions:
              wgpu has rendered to offscreen texture
              GPU → CPU readback (only the canvas pixels)
              tiny-skia blits into framebuffer
        │
softbuffer presents
```

- ~1–2 ms per frame readback at 1080p canvas (acceptable budget)
- Existing UI render path untouched
- wgpu owns its offscreen texture, never the window swapchain

## Cost mitigation

| Cost | Mitigation |
|---|---|
| wgpu cold-start (~100ms device init) | **Lazy-init**: only when first `<canvas>` is created. UI-only apps pay 0ms. |
| wgpu binary size (~2MB) | wgpu feature flags strip unused backends. Phase 1 measures the actual delta and tunes. |
| QuickJS slower than V8 on heavy JS | Phase 3 — move math hot paths to Rust via rquickjs class bindings + build-time import rewriting. |

## Constraints (non-negotiable, per direction)

- Keep softbuffer + tiny-skia. No present-path rewrite.
- Lazy GPU init. UI-only apps pay 0 cold-start cost.
- No browser emulation. No DOM. No WebGPU spec exposed to JS.
- Native plugin shape: each capability is a separate Rust module with
  clean JS-side hooks.
- Tests + benchmarks for each phase.
