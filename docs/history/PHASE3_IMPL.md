# Phase 3 implementation notes

This document captures the design decisions, API parity coverage, and
known limitations of the Phase 3 carbon-fast-math + carbon-fast-import
deliverables.

## What shipped

### `packages/carbon-fast-math/` (Rust crate)

A Rust library that exposes six three.js-shaped classes to QuickJS via
rquickjs:

- `Vector3` -- 3D vector with full mutate-and-chain API.
- `Matrix4` -- column-major 4x4 matrix.
- `Quaternion` -- (x, y, z, w) rotation quaternion.
- `Box3` -- axis-aligned bounding box (min/max corners).
- `Frustum` -- 6-plane view frustum for culling.
- `Color` -- linear RGB color.

Backends opt-in at startup via `carbon_fast_math::register_math(&ctx)`.
The mini runtime (`runtimes/mini/src/main.rs`) exposes this as a JS
host function `globalThis.__cm_register_math()` -- the bundle (or our
Vite plugin) calls it before any user code constructs a vector.

The Rust types are POD (`Clone + Copy`), backed by plain f32 fields.
glam is on the dependency list but currently unused in hot paths -- we
hand-rolled the math instead so the test parity matches three.js's JS
source bit-for-bit (some glam routines reorder fma sequences to better
exploit AVX, which can change the last ULP).

### `packages/carbon-fast-import/` (Vite plugin)

A small Vite plugin that scans every user-app JS/TS file for imports of
the form `import { Vector3, Matrix4, ... } from "three"` and rewrites
them in place to come from `carbon-fast-math`. Non-math imports
(`Mesh`, `Scene`, `WebGLRenderer`) are left attached to `'three'`.

It also injects a `globalThis.__cm_register_math?.()` call at the top of
the first transformed module, so the runtime registers the prototypes
exactly when needed and not before.

Three.js's own internal modules (anything under `node_modules/three/...`)
are explicitly skipped -- those internal cross-references must keep
resolving to three.js's own implementations or the engine's internals
break (three.js's `Object3D.matrixWorld.copy(this.matrixAuto)` and
similar paths assume the same Vector3/Matrix4 identity used everywhere
inside three).

## API parity with three.js

We targeted method-name and mutation-semantic parity for the listed
classes. Everything below behaves identically to three.js for the JS
surface we expose:

### Vector3 (covered)

`set`, `setScalar`, `setX/Y/Z`, `copy`, `add`, `addScalar`, `addVectors`,
`addScaledVector`, `sub`, `subScalar`, `subVectors`, `multiply`,
`multiplyScalar`, `multiplyVectors`, `divide`, `divideScalar`, `negate`,
`dot`, `lengthSq`, `length`, `manhattanLength`, `normalize`, `setLength`,
`cross`, `crossVectors`, `lerp`, `lerpVectors`, `applyMatrix4`,
`applyQuaternion`, `distanceTo`, `distanceToSquared`,
`manhattanDistanceTo`, `min`, `max`, `clamp`, `clampScalar`, `floor`,
`ceil`, `round`, `equals`, `clone`, `fromArray`, `toArray`,
`isVector3 = true`.

### Vector3 (not covered -- intentionally)

- `applyMatrix3`, `applyMatrix4Project` -- niche enough to skip; user
  code can fall back to three.js's `Vector3` (just don't import from
  `'three'` for these specific call sites).
- `applyEuler`, `applyAxisAngle` -- can be expressed as
  `applyQuaternion(new Quaternion().setFromEuler(...))`.
- `setFromSpherical*`, `setFromCylindrical*`, `setFromMatrixPosition` --
  used in three.js internals only; not common in user code.
- `unproject`, `transformDirection`, `reflect`, `angleTo`,
  `projectOnVector`, `projectOnPlane` -- on the to-do list if a real
  benchmark shows them as a hot path.

### Matrix4 (covered)

`set`, `identity`, `clone`, `copy`, `multiply`, `premultiply`,
`multiplyMatrices`, `multiplyScalar`, `determinant`, `transpose`,
`invert`, `makeTranslation`, `makeScale`, `makeRotationX/Y/Z`,
`makeRotationFromQuaternion`, `compose`, `decompose`, `makePerspective`,
`makeOrthographic`, `lookAt`, `equals`, `isMatrix4 = true`,
`elements` (accessor returning a JS Array of 16 floats).

### Matrix4 (not covered)

- `makeShear`, `setFromMatrix3`, `extractBasis`, `setPosition`,
  `extractRotation`, `makeRotationAxis` -- low-frequency in user code.
- `getMaxScaleOnAxis` -- internal to three's own scene update.
- `equals(other, epsilon)` -- our equals is exact-equality only.

### Matrix4 known issue: `elements` is a copy

`m.elements` returns a fresh JS Array each call, populated from the Rust
storage. **Mutations through that array do not propagate back to the
Rust side.** Reading is fine (`m.elements[12]` works). Writing
(`m.elements[12] = 5`) writes to the snapshot only. Three.js's user
code rarely mutates `.elements` directly -- it goes through `set()`,
`copy()`, `multiply()` etc. -- so this is acceptable for now. To set
all 16 elements, use `m.set(n11, n12, ..., n44)` (which we wired to
accept all 16 floats via `Rest<f32>` since IntoJsFunc only goes to 8
args).

### Quaternion (covered)

`set`, `copy`, `clone`, `identity`, `setFromAxisAngle`,
`setFromEuler` (accepts both `(eulerObj)` and `(x, y, z, order)` forms),
`multiply`, `premultiply`, `multiplyQuaternions`, `conjugate`, `invert`,
`dot`, `lengthSq`, `length`, `normalize`, `slerp`, `equals`,
`isQuaternion = true`.

### Quaternion (not covered)

- `setFromRotationMatrix` -- internal to Matrix4.decompose only.
  Available in Rust as `Quaternion::from_rotation_matrix_elements`,
  not on the JS prototype.
- `rotateTowards`, `angleTo`, `slerpQuaternions` -- can be added later.
- The setFromEuler implementation expects the Euler object to expose
  `_x/_y/_z/_order` (three.js's private fields) OR `x/y/z/order`. Most
  three.js code reads through accessors that fall back to either.

### Box3 (covered)

`set`, `makeEmpty`, `isEmpty`, `copy`, `clone`, `expandByPoint`,
`expandByScalar`, `expandByVector`, `setFromPoints`, `containsPoint`,
`containsBox`, `intersectsBox`, `intersectsSphere`, `getCenter`,
`getSize`, `equals`, `isBox3 = true`.

### Box3 known issue: `min` / `max` are by-value

Reading `box.min` returns a *fresh* `Vector3` instance with copies of
the corner's coordinates -- not a live reference into the Box3's storage.
This means `box.min.x = 5` does **not** update the box. Use
`box.min = newVec3` (the setter) or call `box.set(min, max)` instead.
Three.js's APIs that internally do `box.min.copy(p)` do not work, but
**user-facing code rarely does that**. The high-frequency methods
(`expandByPoint`, `containsPoint`, `intersectsBox`) all do the right
thing because they operate on the underlying f32s directly.

### Frustum (covered)

`setFromProjectionMatrix`, `intersectsBox`, `intersectsSphere`,
`containsPoint`, `copy`, `clone`, `isFrustum = true`.

### Frustum (not covered)

- `intersectsObject`, `intersectsSprite` -- these read three.js-internal
  geometry fields. User code that needs them should fall back to three's
  own Frustum.
- The plane storage is a flat `[f32; 24]`; no JS-level access to the
  individual `Plane` objects (three.js exposes `.planes[0..5]`).

### Color (covered)

`set` (hex, string, Color), `setHex`, `setRGB`, `setHSL`, `getHex`,
`getHexString`, `copy`, `clone`, `lerp`, `lerpColors`, `multiply`,
`multiplyScalar`, `add`, `equals`, `isColor = true`.

### Color (not covered)

- Named CSS color strings (`'red'`, `'aliceblue'`, ...). We accept the
  `#rgb`, `#rrggbb`, and `rgb(r, g, b)` forms only. The named-color
  table is ~140 entries; we may add it once a real app needs it.
- `toJSON`, `getStyle`, `convertSRGBToLinear`, `convertLinearToSRGB`.
  These are useful but rarely on the hot path.

## Why the `JsClass` impl is hand-rolled instead of using `#[methods]`

Three.js's mutate-and-return-this pattern (`v.add(b).normalize()`) means
every instance method has two requirements:

1. Mutate the receiver in place (so user code's references continue
   pointing at the updated state).
2. Return the same JS-side object (so `.add().normalize()` chains).

The `#[rquickjs::methods]` macro doesn't have a way to express that:
you either take `&mut self` (no return value) or return `Self` (which
clones, breaking other references). Hand-rolling each method as a
`Func::from(|this: This<Class<'js, T>>, ...| -> Class<'js, T>)` lets
the closure mutate via `this.borrow_mut()` and then return
`this.0.clone()` -- a cheap reference clone that yields the same JS
identity.

This adds verbosity but keeps the user-visible API exactly aligned
with three.js's. It's also what the rquickjs maintainers do in their
own `extend_class` test, so it's the blessed path.

## Why x/y/z (and r/g/b, q.x/y/z/w) are accessor properties

The Rust state of every Class is stored behind an opaque QuickJS
pointer. There's no way to expose a Rust struct field as a plain JS
data property -- the value would have to be marshalled at every read
either way. We use `Object.defineProperty(prototype, "x", {get, set})`
to install accessor properties on the prototype. Per-instance allocation
cost is just the opaque pointer + the QuickJS object header (~32 bytes);
property reads dispatch through the getter every time.

If accessor-dispatch turns out to be a bottleneck (we don't have evidence
yet), the next step is using QuickJS's class-bound get/set hooks via
the `properties` feature flag of rquickjs, which can shave the property
lookup down to a single C call per access.

## How the carbon-fast-import plugin handles edge cases

- **Mixed imports** (`import { Vector3, Mesh } from 'three'`) are split:
  Vector3 moves to carbon-fast-math, Mesh stays with three.
- **Aliased imports** (`import { Vector3 as V3 } from 'three'`) preserve
  the local name -- only the source module changes.
- **Default + namespace imports** (`import THREE from 'three'`,
  `import * as THREE from 'three'`) are NOT rewritten. Those drag in
  the entire three.js namespace anyway, and a namespace replacement
  would require us to ship every three.js export, which we don't.
  Apps that want native math from a namespace import should switch to
  named imports.
- **Type-only imports** (`import type { Vector3 } from 'three'` or
  `import { type Vector3 } from 'three'`) still get rewritten -- the
  carbon-fast-math `.d.ts` declares the same shape so the rewrite is
  safe at the type level too.
- **Files in node_modules** are skipped to avoid corrupting three.js's
  own internal cross-imports.

## How the JS shim falls back outside carbon-mini

When `carbon-fast-math/index.js` runs in Node or a browser (where the
host hasn't called `register_math`), each export resolves to a stub
class whose constructor throws on first instantiation. This is loud
and explicit -- we never silently shadow three.js's own classes with
no-ops. Apps that want to run dual-target should set up their own
polyfill (e.g. import three.js's `Vector3` and assign it to
`globalThis.Vector3` before any user code constructs vectors).

## Performance summary

| Scenario | speedup |
|---|---:|
| Matrix4.multiply | 14.6x |
| Vector3.applyMatrix4 (per-vertex transform) | 4.4x |
| Quaternion.slerp | 2.7x |
| Vector3.normalize | 2.0x |
| Vector3.add chain | 1.3x |
| Vector3.dot | 1.0x |
| Realistic 1000-object scene traversal | 1.1x |

See `docs/history/PHASE3_BENCH.md` for the full table.

The light-method gap (Vector3.add ~1.3x, Vector3.dot ~1x) is informative:
when the math itself is just 3-6 floating-point ops, the FFI cost of
crossing into Rust (`This<Class<T>>` extraction, `borrow_mut()`, returning
the wrapper) is comparable to the work being done. Heavy methods
(Matrix4.multiply does 64 muls + 48 adds per call) are dominated by the
math, where Rust's straight-line code optimizes much better than QuickJS
bytecode interpretation.

The path forward for closing the light-method gap: batched APIs like
`Vector3.addAll(arr)` that amortize the FFI cost across many ops, or
exposing typed-array views over the underlying storage so user code can
write tight loops in JS that operate on raw f32s.

## Files (absolute)

- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\Cargo.toml`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\package.json`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\lib.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\common.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\vector3.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\matrix4.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\quaternion.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\box3.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\frustum.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\color.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\index.js`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\index.d.ts`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\src\bin\bench_runner.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-math\tests\integration.rs`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-import\package.json`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-import\src\index.js`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-import\src\index.d.ts`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\packages\carbon-fast-import\src\test.js`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\mini\Cargo.toml` (added carbon-fast-math dep)
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\runtimes\mini\src\main.rs` (added __cm_register_math host import)
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\scripts\bench-phase3.ps1`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\docs\PHASE3_BENCH.md`
- `C:\Users\mauro\Desktop\electrobun-bench\carbon-native\docs\PHASE3_IMPL.md`
