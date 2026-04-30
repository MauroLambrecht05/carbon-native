# Phase 1.5 Contracts (locked)

These contracts let four parallel agents work on different parts of the GPU
executor without integration friction. Every agent writes against these
exact shapes; the integrator agent (1.5δ) wires them together.

## Vertex layout (interleaved, single buffer)

```
struct Vertex {
  position: vec3<f32>,   // 12 B  offset  0
  normal:   vec3<f32>,   // 12 B  offset 12
  uv:       vec2<f32>,   //  8 B  offset 24
  color:    vec4<f32>,   // 16 B  offset 32
}                        // total 48 B per vertex, alignment 16
```

Geometry agent uploads this exact stride. Shaders consume locations
@location(0) position, @location(1) normal, @location(2) uv, @location(3) color.

## Bind group layouts

### Group 0 — frame uniforms (camera + lights)
- @binding(0) `Camera`: view (mat4) + proj (mat4) + position (vec4)  → 144 B padded to 160
- @binding(1) `Lights`: ambient (vec4) + directionalCount (u32) + pointCount (u32) + pad (vec2) + directional[4] + point[8]
  - DirectionalLight: direction (vec4) + color (vec4)  → 32 B
  - PointLight: position (vec4) + color (vec4) + falloff (vec4: range, decay, _pad, _pad)  → 48 B

### Group 1 — per-mesh uniforms
- @binding(0) `Transform`: model (mat4) + normalMatrix (mat3 padded as 3×vec4)  → 64 + 48 = 112 B padded to 128

### Group 2 — material (variant per material type)
- Basic:    @binding(0) MaterialBasic { color (vec4), opacity (f32), pad (vec3) }
- Standard: @binding(0) MaterialStd   { color (vec4), metalness (f32), roughness (f32), opacity (f32), pad (f32) }
- Phong:    @binding(0) MaterialPhong { color (vec4), specular (vec4), shininess (f32), opacity (f32), pad (vec2) }
- @binding(1) optional `texture_2d<f32>` (mapTexture)
- @binding(2) optional `sampler` (mapSampler)

## Texture handling

When a material has `map`, the executor binds the texture (RGBA8Unorm) and
sampler (linear, repeat). Otherwise binding 1+2 use a 1×1 white default.

## Topology mapping (DrawCommand → wgpu)

| DrawCommand variant | wgpu PrimitiveTopology |
|---|---|
| `mesh`           | `TriangleList`         |
| `line`           | `LineList`             |
| `points`         | `PointList`            |
| `mesh + LineSegments mode` | `LineList`   |

Other render-state defaults: cull-mode `Back` (overridden if material
`side === DoubleSide` → `None`), depth-test enabled, depth-write enabled,
RGBA8Unorm color target, Depth32Float depth target.

## Command JSON wire format (1.5δ implements parser)

Phase 2's `DrawCommand[]` is `JSON.stringify`-ed and passed via a single
host-binding call. 1.5δ parses it. Schema is `packages/carbon-three-renderer/src/types.ts` —
fields verbatim. Interleaved vertex data arrives as base64-encoded
`Float32Array`/`Uint16Array` (the encoder is in 1.5δ's command-emit path).

Geometry agent's cache is keyed by `geometryId` (a number Phase 2 gives
each unique BufferGeometry). Texture cache is keyed by `textureId`.

## Module ownership map

| Agent | Files (new only) | Files modified | Public API exposed to 1.5δ |
|---|---|---|---|
| 1.5α | `runtimes/mini/src/shaders/{basic,standard,phong}.wgsl`, `runtimes/mini/src/material.rs` | none | `Material::pipeline_descriptor(device, format)`, `Material::write_uniform(buf, props)` |
| 1.5β | `runtimes/mini/src/geometry.rs` | none | `GeometryCache::upload(device, queue, id, vertices, indices) -> &GeometryGpu`, `GeometryGpu { vbuf, ibuf, count }` |
| 1.5γ | `runtimes/mini/src/uniforms.rs` | none | `FrameUniforms::upload(device, queue, camera, lights)`, `MeshUniforms::upload(device, queue, transform)` |
| 1.5δ (later) | none | `gpu.rs`, `main.rs` | `__carbon_canvas_execute_commands(canvasId, jsonString)` |

The integrator (1.5δ) imports α, β, γ as Rust modules and orchestrates them.

## Shader entry-point names (locked)

`vs_main` for vertex stage, `fs_main` for fragment stage, in every shader.
1.5δ relies on this when building pipelines.

## Color spaces

Inputs (mesh vertex colors, material colors) are sRGB-decoded already
(three.js gives us linear). Outputs render directly to RGBA8Unorm. We
do not gamma-correct in the shader at this phase. (If gamma looks wrong
post-integration, a single `.fs_main` line fix handles it.)

## Out of scope for Phase 1.5

- ShaderMaterial (custom user shaders)
- Post-processing
- Compute shaders
- Skinned meshes
- Instanced rendering (single-instance per mesh draw is fine for now)
- Multisampling

These ship as separate native plugins later, per the GPU_PLAN.
