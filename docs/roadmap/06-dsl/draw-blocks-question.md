# Choice: keep `draw F() {}` blocks, demote to runtime API, or kill entirely?

This is the second-biggest CHOICE in the DSL epic, after `keep-subset-or-kill.md`. It is not nested under that one — it is parallel to it. If `keep-subset-or-kill.md` lands on Option A (keep all eight), this file is settled in favour of keeping the keyword form. If it lands on Option C (kill the DSL entirely), this file is settled in favour of killing the construct. The interesting case is Option B (subset to five), where the keyword-form question is genuinely open and the answer changes which of three quite-different shapes carbon-native ships for high-density paint workloads.

There are three real options, and the trade-off between them is unusual: the *runtime* (the flat op-list, the side tables, the per-frame batching across siblings) is genuinely useful and survives in two of the three positions. What changes between the positions is what the *source-code shape* looks like and whether the compile-time guards (no JSX, no `await`, no signal reads inside paint) are enforced by a Babel visitor, by a lint rule, or not at all.

This document lays out all three and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which position, and I'll write the consequences into the rest of this folder, into `07-renderer/canvas-plugin-and-wgpu.md`, and into `02-binary-size-and-cold-start/extract-wgpu.md` (where it interacts with how apps that need GPU canvas opt in).

## What `draw` blocks do today, on paper

The construct, from `carbon-ideas/DSL/docs/08-draw-blocks.md`:

```tsx
draw Sparkline({ data, w, h }: SparklineProps) {
  rect(0, 0, w, h, { fill: "#1a1a1f" });
  path((p) => {
    p.moveTo(0, h - data[0] * h);
    for (let i = 1; i < data.length; i++) {
      p.lineTo((i / (data.length - 1)) * w, h - data[i] * h);
    }
  }, { stroke: "#7c5cff", strokeWidth: 1.5 });
}

// elsewhere in JSX:
<Sparkline data={cpu()} w={200} h={48} />
```

After the textual preprocessor and the Babel visitor, the body is lowered into a `__drawList(($) => { ... })` call whose closure issues op-list ops via the `$` ambient. The ops emitted (`rect`, `circle`, `path`, `text`, `image`, `clip`, `unclip`, `transform`, `push`, `pop`, plus calls to other `draw` blocks via `$.subdraw(...)`) are encoded into a flat `Uint32Array` with side tables for paint, text, and path data. The op stream crosses the FFI boundary to the engine as a typed-array memcpy — no per-op allocation, no per-op JS object, no GC pressure per frame.

The compile-time guards are non-trivial:

- **DRW001** rejects any JSX inside the body. JSX is for the scene graph; paint code shouldn't produce scene-graph nodes.
- **DRW002** rejects `await` inside the body. Paint runs per frame; awaiting anything inside paint guarantees the frame is dropped.
- **DRW003** rejects calls to known Solid signal accessors (recognised by walking scope to find the `VariableDeclarator` that came out of `createSignal`). A signal read inside paint silently moves the read onto the hot path; the developer almost never wants that.
- **DRW004** rejects calls to identifiers that are neither in the reserved op set nor user-declared `draw` blocks.

Every paint primitive carbon-native supports today is in the closed vocabulary above. New primitives require a DSL minor bump (per `09-versioning.md`). The closed vocabulary is the one place in carbon-native where the framework explicitly trades extensibility for static validation: the developer cannot add a `bezierFan` op without changing the DSL plugin, but in exchange every `bezierFan(...)` call site is statically known to the encoder.

The runtime layer underneath is independent of the syntax. The op-list encoder, the paint-id intern table, the per-frame `DrawNode` that batches sibling op lists into one paint pass, the `subdraw` inlining — all of that lives in `@carbon/runtime` (or `@carbon/dsl-runtime`, depending on the package split decision in `keep-subset-or-kill.md`'s sub-question 2). The DSL visitor's contribution is recognising the `draw F() { ... }` shape and emitting a call into that runtime.

## What's load-bearing and what's decoration

Three properties of `draw` blocks compound to make the construct genuinely useful:

The *flat op-list runtime* avoids per-primitive component overhead. A 200-point chart that uses a `draw` block emits 200 ops into a typed array at ~32 bytes per op; the engine reads them in one pass. The same 200-point chart written as 200 `<Rect />` JSX nodes allocates 200 component instances, 200 reactive scopes, 200 layout-tree nodes, and produces 200 separate paint commands. The op-list is around two orders of magnitude cheaper per primitive.

The *closed vocabulary* makes the encoder simple. Each op has a known argument layout, so the encoder can pack into a typed array without runtime reflection. An open vocabulary (where any function call inside the body becomes an op) needs a registration table at runtime and a slower marshaller for unknown ops. The closed set is what makes the per-op cost flat.

The *compile-time guards* (DRW001–DRW004) catch a class of bug that's hard to catch later. A signal read inside paint doesn't crash. JSX inside paint doesn't crash. They produce subtly wrong behaviour (stale frames, wrong scene-graph composition) that the developer will spend hours debugging. Catching at build time prevents the class.

The first two of those properties live in the runtime. The third lives in the visitor. **The question this file is asking is whether the third property is worth a keyword form, or whether a runtime API + lint rule is enough.**

## Position A — keep `draw F() {}` blocks as DSL syntax

Ship the construct as `carbon-ideas/DSL/docs/08-draw-blocks.md` specifies. Visitor in `babel-plugin/src/visitors/draw-block.ts` is mostly written. The textual preprocessor handles the `draw F(...) { ... }` parsing trick (rewriting to `draw: function F(...) { ... }` before `@babel/parser` reads the file).

**What it buys:**

- The compile-time guards land. JSX, `await`, and signal reads inside paint are rejected at build with code-frame errors. The reviewer experience is "this PR added a signal read inside paint, the build fails, the PR can't merge until fixed." That's a strictly better outcome than runtime detection.
- The keyword form reads cleanly. `draw Sparkline({ data, w, h }) { rect(...) }` is one line of declaration plus one line per primitive. The developer's intent (this is a paint function, not a JSX-returning function) is visible at the declaration site.
- The closed vocabulary is enforced syntactically. A user typing `bezierFan(...)` inside a `draw` block gets a DRW004 with a `did you mean` suggester against the op list. The mistake is caught immediately.
- The construct's identity ("carbon-native has a paint DSL") is preserved. For app authors building chart-heavy or visualization-heavy apps, this is the framework's most-distinctive feature relative to Solid + DOM or Solid + Canvas.

**What it costs:**

- The textual preprocessor stays for this construct. `draw F(...) { ... }` is not valid TypeScript without the `: function` rewrite. As `02-compilation.md` notes, this is the one piece of textual munging in the build. ±1-character source-map drift on `draw F` lines is permanent. SWC/Oxc port path is blocked for this construct unless the preprocessor is reimplemented in the new substrate.
- The visitor is around 700 LOC: shape recognition, scope walking for DRW003, JSX walker for DRW001, op-name resolution against the reserved set, `subdraw` inlining for `draw → draw` calls, source-map plumbing. This is the largest single visitor in the DSL.
- The closed vocabulary is itself a maintenance bill. Every new paint primitive (gradient fills, stroke caps, blur filters, mask layers) is a DSL minor bump plus an encoder change plus a runtime change plus a snapshot-test fixture plus a documentation page. The ops the spec lists today (`rect`, `circle`, `oval`, `line`, `arc`, `path`, `text`, `image`, `clip`, `unclip`, `transform`, `push`, `pop`, `subdraw`) cover most of what tiny-skia exposes, but not all of it, and tiny-skia itself evolves.
- Codemods at major bumps. If we ever change the runtime helper signature (e.g. `__drawList(build)` becomes `__drawList(build, hints)`), every `draw F()` declaration has to be rewritten by a codemod that handles labelled-statement abuse. This is bespoke; standard codemods rewrite imports or function calls.

**Comparables:**

- **Vue's `<template>` block.** Closed vocabulary of element tags + directives, inside an SFC compiler. Vue gets to enforce the closed set syntactically because the template is parsed as not-JS. Carbon's `draw` block isn't an SFC; it's a function body inside a `.tsx` file, so the closed-set enforcement happens via Babel-visitor pattern matching rather than parser-level distinctions. Vue's experience: the closed set keeps growing, and growing the set is compiler-team work.
- **GLSL or MSL inside a JS embedded-language.** Some libraries (Three.js shaders, Metal compute kernels) ship as template literals: `` glsl`void main() { ... }` ``. The "language inside a string" approach gets you static validation via a separate parser, but the developer loses IDE support inside the literal unless a tsserver plugin handles it. Carbon's `draw` block keeps IDE support because it's still TypeScript syntactically.
- **JetPack Compose's `Canvas` + `drawScope`.** Kotlin lambda receiver, closed vocabulary of draw operations, statically validated by the compiler. The shape Position A targets — a function-receiver style with reserved ops — except Compose gets it via Kotlin's lambda-with-receiver feature, which TypeScript doesn't have. The DSL keyword form is the carbon equivalent.
- **SwiftUI's `Canvas`.** Closure-based, open vocabulary (any `GraphicsContext` method works). Closer to Position B than A — runtime API with no compile-time vocabulary check.

**Effort to ship from current state:** medium. The visitor is mostly written; wiring into the active build, polishing the diagnostics, writing the snapshot fixtures, integrating with the runtime's `DrawNode` batching are real but bounded. Estimate 4–6 weeks.

**Risk profile:** medium. The risk is that two or three years in, app authors are mostly writing JSX with the canvas plugin (Position C territory) and the `draw` keyword form is the framework's `printf("hello world")` — used in tutorials, used in the kitchen demo, never used in production apps. We'd be paying the preprocessor cost forever for a construct nobody uses.

## Position B — demote `draw` to a runtime API

Drop the keyword form. Drop the textual preprocessor's `draw F(...) { ... }` rewrite. Drop visitor `draw-block.ts`. The runtime op-list, side tables, sibling batching, and `subdraw` inlining all stay — they ship as plain runtime APIs.

The source-code shape becomes:

```tsx
import { createDrawList } from "@carbon/runtime";

function Sparkline({ data, w, h }: SparklineProps) {
  return createDrawList(($) => {
    $.rect(0, 0, w, h, { fill: "#1a1a1f" });
    $.path((p) => {
      p.moveTo(0, h - data[0] * h);
      for (let i = 1; i < data.length; i++) {
        p.lineTo((i / (data.length - 1)) * w, h - data[i] * h);
      }
    }, { stroke: "#7c5cff", strokeWidth: 1.5 });
  });
}
```

The closed-vocabulary property survives because the `$` ambient has a typed interface — `$.rect`, `$.path`, `$.text`, etc. — and TypeScript will reject calls to `$.bezierFan` because the interface doesn't declare it. The op-list encoder, side tables, and `DrawNode` batching are unchanged. From the runtime's perspective, this is the same code as Position A.

What changes is the compile-time guards. They become a *lint rule* that runs against the body of any function passed to `createDrawList`:

- JSX inside the body: lint rule rejects.
- `await` inside the body: lint rule rejects.
- Signal reads inside the body: lint rule rejects (recognised by an ESLint rule that walks scope to find `createSignal` declarations, the same logic the Babel visitor does).

The lint rule runs in the IDE (red squiggle on bad code) and in CI (eslint exit non-zero). It does not run in the bundler. A user who turns off the lint rule and ships JSX inside a `createDrawList` body produces broken paint — no compile error, no runtime error at the bundler stage, just wrong frames at runtime.

**What it buys:**

- No textual preprocessor for `draw`. Every other DSL construct in the subset is already AST-level; dropping `draw` makes the whole pipeline AST-level. SWC/Oxc port path is unblocked.
- The visitor budget drops by ~700 LOC. The runtime budget is unchanged (the op-list, the side tables, the `DrawNode` batching all ship regardless).
- The construct is compositional with TypeScript's import system. `import { createDrawList } from "@carbon/runtime"`. `import * as Draw from "@carbon/runtime/draw"`. A user who wants to alias or namespace can. A user who wants to write their own factory wrapper around `createDrawList` can.
- The closed vocabulary is enforced *typewise* rather than via DRW004. Users typing `$.bezierFan(...)` get a TypeScript error from `tsc` ("Property 'bezierFan' does not exist on type 'DrawContext'"). Adding new ops is adding methods to the `DrawContext` interface plus a runtime implementation; no DSL minor bump needed.
- Contributor onboarding drops. A developer who knows `useEffect`, `useLayoutEffect`, `useMemo` understands `createDrawList` immediately — it's a hook-shaped factory. They don't have to learn what a `draw F() { ... }` block is or why it parses differently.
- We keep the option to add the keyword form later as syntactic sugar over the runtime API if real demand emerges. Removing the keyword form after shipping it is hard. Adding it after we know users want it is easy.

**What it costs:**

- The compile-time guards become lint guards. A lint rule is strictly weaker than a build error — users can disable it, override it per-line, miss it in pre-merge CI. The DRW001–DRW003 errors today are unavoidable; the lint-rule version is avoidable by anyone who wants to.
- DRW003 (signal reads inside paint) is the guard we'd most regret losing as a hard error. The bug it catches is the worst-shape paint bug — a signal read silently put on the per-frame hot path, producing intermittent slowness or skipped frames. A lint rule catches it in pre-merge but doesn't stop a refactor that introduces it locally before CI runs. We'd see this bug occasionally in user code where Position A would never see it.
- The keyword form reads slightly nicer than the call form for declaration-heavy paint code. `draw Sparkline({ data, w, h }) { ... }` vs `function Sparkline({ data, w, h }) { return createDrawList(($) => { ... }) }`. Two extra lines of wrapping per draw component. Tolerable but real.
- The "carbon-native has a paint DSL" identity dilutes. The framework's pitch becomes "Solid + tiny-skia + plugins + capability codegen + an op-list runtime API for hot paint paths" instead of "...+ a draw DSL." Shorter pitch is uglier.
- We lose the syntactic distinction between "this function returns JSX" and "this function returns a draw list." Today, the keyword form makes it impossible to mistake a `draw` block for a JSX component; in Position B, both are functions returning a renderable. Code review gets slightly less informative.

**Comparables:**

- **SwiftUI's `Canvas`.** Exactly Position B's shape: a closure that takes a `GraphicsContext` and issues drawing calls. No keyword form. The closed vocabulary is enforced by `GraphicsContext`'s method signature. Ships in production apps. Works fine.
- **JetPack Compose's `Canvas`.** Similar shape, a `DrawScope` lambda receiver, closed vocabulary of methods. Compose has lambda-with-receiver as a Kotlin feature so the call sites read as `drawRect(...)` rather than `$.rect(...)`, which is a Kotlin language win not available to us.
- **HTML5 Canvas's `getContext('2d')`.** The runtime API approach taken to its extreme — fully imperative, fully runtime, no compile-time vocabulary check. It works because `CanvasRenderingContext2D` is a stable interface that browsers maintain. We'd want our `DrawContext` to be similarly stable.
- **React Three Fiber's `useFrame` + JSX-shape primitives.** Different shape: a JSX-tree of `<mesh>`/`<material>`/etc. with reactive props. Closer to Position C below. R3F authors can write either declaratively (JSX) or imperatively (`useFrame` callback); the Position B shape is the imperative half of that.
- **Skia's `SkCanvas` directly** (in C++/Rust apps). Pure runtime API. No compile-time check. Used by every Skia app. The escape hatch model.

**Effort to ship from current state:** small. The runtime work (op-list, batching, side tables) ships regardless and is per the existing spec. Dropping the visitor is removing code. Writing the lint rule is a few hundred lines of ESLint visitor work. Writing the new runtime helper export is a few dozen lines. Estimate 1–2 weeks.

**Risk profile:** low. The runtime keeps the perf properties; the source shape becomes a TS idiom. If the lint rule turns out to miss real bugs, we add a Babel visitor that runs the same checks at build time — strictly additive, no syntax change. We've kept the door open in both directions.

## Position C — kill `draw` entirely; use `<Canvas>` JSX from the canvas plugin

The most aggressive position. Drop both the keyword form and the runtime op-list. Apps that need high-density paint write JSX with the `<Canvas>` element from the `carbon-canvas` plugin (per `07-renderer/canvas-plugin-and-wgpu.md`). The plugin owns wgpu and a GPU-backed paint path. Apps that don't need GPU — sparklines, simple charts, custom widgets — express them as ordinary `<Rect />` / `<Path />` / `<Text />` JSX components with a layout-light scene-graph node per primitive.

The source-code shape:

```tsx
import { Canvas } from "@plugins/carbon-canvas";

function Sparkline({ data, w, h }: SparklineProps) {
  return (
    <Canvas width={w} height={h}>
      {(ctx) => {
        ctx.fillRect(0, 0, w, h, "#1a1a1f");
        ctx.strokePath((p) => {
          p.moveTo(0, h - data[0] * h);
          for (let i = 1; i < data.length; i++) {
            p.lineTo((i / (data.length - 1)) * w, h - data[i] * h);
          }
        }, { color: "#7c5cff", width: 1.5 });
      }}
    </Canvas>
  );
}
```

Or, for non-GPU paint, ordinary scene-graph components:

```tsx
function Sparkline({ data, w, h }: SparklineProps) {
  return (
    <View style={{ width: w, height: h, background: "#1a1a1f" }}>
      <Path stroke="#7c5cff" strokeWidth={1.5} d={...} />
    </View>
  );
}
```

The op-list runtime goes away. The flat-tuple typed-array encoding goes away. The closed vocabulary goes away. The compile-time DRW guards go away. The framework ships one paint surface (the kernel's tiny-skia + scene graph) for ordinary paint, and one escape hatch (the canvas plugin) for GPU-backed paint.

**What it buys:**

- The framework's surface collapses. No `@carbon/dsl-runtime` package. No op-list encoder to maintain. No `DrawNode` batching to debug. No closed-vocabulary versioning to manage.
- Apps that genuinely need GPU (3D scenes, real-time video filters, particle systems, custom shaders) get the canvas plugin's GPU pipeline directly. Position A and B both leave those apps in a weird middle place — the op-list is CPU-side and bound to tiny-skia, so apps that need GPU still have to drop down to `<Canvas>` for GPU work and use draw blocks for hot CPU paint, which is two paint shapes.
- The framework's identity simplifies. "carbon-native renders with tiny-skia for ordinary UI and offers `<Canvas>` for GPU work." One sentence, no DSL mention.
- The closed-vocabulary maintenance bill goes away. New paint primitives are scene-graph component additions or canvas plugin features; neither is a DSL minor bump.

**What it costs:**

- The flat op-list's perf advantage disappears for CPU paint. A 200-point chart written as 200 `<Path />` JSX nodes allocates 200 component instances. For some apps (charts, sparklines, dashboards) this is the difference between 60 Hz and 30 Hz. The damage-tracking work in `07-renderer/damage-tracking.md` mitigates the cost — unchanged paint subtrees are cached as pixmaps, so the per-primitive allocation cost is amortised across frames — but the *first* paint of a 200-primitive subtree is still slower than the op-list version.
- Apps that don't need GPU but want high-density CPU paint have no good answer. They either over-pay in scene-graph allocation (Position C with JSX), or they pull in the canvas plugin's wgpu (~2.5 MB) just to get a flat-paint API. The wgpu pull is what `02-binary-size-and-cold-start/extract-wgpu.md` is trying to *avoid* by default.
- The DRW guards are gone entirely. Signal reads inside a `<Canvas>` callback don't trip anything; they just produce a per-frame read on the wrong axis. JSX inside the callback doesn't make sense (the callback receives a `ctx` and returns void) but isn't statically rejected. We'd see paint bugs we don't see today.
- The `draw` keyword form's identity is gone, *and* the runtime API is gone, *and* the closed-vocabulary perf model is gone. We've thrown out everything carbon-native does for high-density paint in exchange for a smaller runtime.
- We lose the ability to ship cross-component op-list batching. Sibling `draw` components today share a `DrawNode` parent and emit one paint pass for the combined op streams. Sibling `<Canvas>` components are independent textures composited into the surface — the batching property doesn't transfer. For an app rendering 50 small charts in a grid, this is a real perf regression.

**Comparables:**

- **HTML5 + Canvas-only.** What the web does: ordinary DOM for ordinary UI, `<canvas>` for everything else. Works because the DOM's per-element cost is amortised by the browser engine across decades of work. Carbon's scene graph is younger; per-element cost is higher relative to a flat op-list.
- **Native UIKit / AppKit.** Component-tree for ordinary UI, `CAMetalLayer` or `CAOpenGLLayer` for GPU paint. No equivalent of `draw` blocks; high-density paint always goes through the GPU layer. Apple's framework can afford this because GPU is on by default; carbon-native can't because we're CPU-rastered.
- **React Native + Skia.** `<Canvas>` from `@shopify/react-native-skia` for everything paint-heavy. Works. Has a perf cost for high-element-count subtrees that `react-native-skia` mitigates via batching. Closer to Position C but for GPU paint specifically.
- **Solid + DOM + canvas.** What a Solid web app does today: JSX for the DOM, `getContext('2d')` for canvas. The op-list isn't present.

**Effort to ship from current state:** small. Drop the op-list runtime and visitor. Document `<Canvas>` as the high-density paint answer. Add a "you probably want `<Canvas>`" hint to the upgrade guide. Estimate 1–2 weeks.

**Risk profile:** medium. Low immediate risk — the framework simplifies. Medium long-term risk — apps that today would have used `draw` blocks now either over-pay in scene-graph cost or are forced into the GPU plugin. The "tiny kernel for ordinary UI" pitch survives; the "high-density CPU paint without GPU" pitch evaporates.

## What the question really is

Stripping away the surface differences: **how distinct should carbon-native's paint surface be from the scene-graph surface, and how much of that distinction lives in the build vs the runtime vs the lint?**

If the answer is "very distinct, and in the build": Position A. Keyword form, build-time guards, closed vocabulary as syntactic identity.

If the answer is "very distinct, but the distinction is the runtime API and a lint rule": Position B. No keyword form, runtime API, lint guards.

If the answer is "not very distinct; ordinary UI is JSX and high-density paint is the GPU plugin": Position C. No paint DSL, no op-list runtime.

The "what does the syntax buy" argument lands hardest on the choice between A and B. The runtime is identical in both. The closed vocabulary is enforced in both — by visitor in A, by typed interface in B. The only thing the syntax buys is the build-time guards as hard errors instead of lint warnings, plus a slightly cleaner declaration shape. Whether those are worth the textual preprocessor + 700 LOC visitor is the load-bearing trade.

The choice between B and C is different. It's about whether the op-list runtime ships at all. The runtime is real engineering effort — encoding, side tables, batching, FFI marshalling — but it's also the one thing carbon-native does that nothing else does: a CPU-side flat-paint API with sibling batching across components. Killing it means apps that today would benefit from it pay scene-graph cost instead. That's a real DX/perf regression for chart-heavy or visualisation-heavy apps.

## Comparison table

| Dimension | A: keep keyword form | B: runtime API + lint | C: kill entirely |
|---|---|---|---|
| Effort from current state | 4–6 weeks visitor + polish | 1–2 weeks runtime + lint | 1–2 weeks teardown |
| Textual preprocessor | yes (for `draw F`) | no | no |
| Op-list runtime | ships | ships | does not ship |
| Sibling batching across components | yes | yes | no |
| Compile-time DRW001 (no JSX) | build error | lint warning | n/a |
| Compile-time DRW002 (no `await`) | build error | lint warning | n/a |
| Compile-time DRW003 (no signal reads) | build error | lint warning | n/a |
| Closed vocabulary enforcement | DRW004 build error | tsc property error | n/a |
| New paint primitive cost | DSL minor + visitor | runtime interface addition | scene-graph component or canvas plugin |
| SWC/Oxc port path | blocked (preprocessor) | unblocked | unblocked |
| High-density CPU paint perf | best | best | worst |
| GPU paint integration | separate (canvas plugin) | separate (canvas plugin) | unified |
| Contributor onboarding | new keyword shape | runtime hook idiom | only JSX |
| Identity differentiator | "carbon has a paint DSL" | "carbon has an op-list runtime" | "carbon has tiny-skia + canvas" |
| Reversibility | hard to remove keyword form once shipped | easy to add keyword form later | hard to add op-list back later |

## What the runtime keeps regardless

A subtle point worth pulling out: in Positions A and B, the *same* runtime ships. The op-list encoder, the paint-id intern table, the `DrawNode` per-frame batching across siblings, the `subdraw` inlining, the typed-array memcpy across the FFI boundary — none of that depends on the source-code shape. Position A and Position B are different *front-ends* to the same back-end.

This is why Position B is the "demote, don't kill" framing. The valuable engineering work — the flat-paint runtime — is preserved. What's dropped is the keyword recognizer in the build pipeline. The op-list runtime is genuinely useful even without the syntax; that's the load-bearing claim of Position B.

Position C is the genuine kill: the runtime work goes away too. Apps that need high-density paint reach for the GPU plugin (which has its own runtime, owned by `carbon-canvas`, integrated into the kernel via the compositing path described in `07-renderer/canvas-plugin-and-wgpu.md`). The kernel itself doesn't ship a flat-paint API.

## Interaction with the canvas plugin

The decision here interacts with `07-renderer/canvas-plugin-and-wgpu.md` and `02-binary-size-and-cold-start/extract-wgpu.md` in a specific way.

In Position A and B, the canvas plugin handles GPU paint and the op-list handles CPU paint. Apps pick whichever fits the workload. A chart-heavy app uses `draw` blocks (or `createDrawList`) for the chart and stays CPU-only. A 3D-viewer app uses `<Canvas>` for the 3D and pulls in wgpu via the plugin.

In Position C, the canvas plugin is the only escape hatch from the scene graph. Apps that want flat paint go through the canvas plugin even if they don't need GPU. The plugin would have to grow a non-GPU back-end (a softbuffer-backed `<Canvas>` for apps that want flat-paint API without wgpu), which is more work for the canvas plugin and blurs its scope.

This is part of why Position C is the more disruptive choice than it looks. It's not just "drop the DSL construct"; it's "now the canvas plugin has to cover both GPU and high-density CPU paint, which is a wider scope than its current design."

## Prior-art summary by precedent

- **Want to match SwiftUI** (closure-based runtime API, closed vocabulary via context type): Position B exactly.
- **Want to match JetPack Compose** (closed-vocabulary lambda receiver, statically validated): closest to Position A, but Compose gets the syntax via Kotlin's lambda-with-receiver feature, which we don't have. Position A is the carbon equivalent.
- **Want to match Vue's `<template>`** (closed vocabulary inside an SFC compiler): Position A in spirit, but Vue gets it via SFC parsing, which we don't have.
- **Want to match HTML5 + canvas** (scene graph for everything, canvas for escapes): Position C.
- **Want to match React Three Fiber** (JSX components for primitives, useFrame for hot paths): hybrid between B and C — JSX for declarative paint, runtime callback for imperative.

## My recommendation if you want one

You said don't pre-decide, so I won't. But I'll flag where I'd lean: Position B is the answer that survives every plausible future. It preserves the load-bearing op-list runtime (the one thing carbon-native does that nothing else does for CPU-side flat paint), drops the textual preprocessor cost, keeps the closed vocabulary enforced via TypeScript's type system rather than a custom visitor, and leaves the door open to add the keyword form back as syntactic sugar in v2 if real users demand it. The DRW guards become lint warnings, which is genuinely weaker than build errors but is the price of dropping the visitor. For the bug class DRW003 catches (signal reads inside paint), the lint rule plus a runtime warning when a `createDrawList` callback runs unexpectedly often is a workable second-best.

Position A is what you'd pick if "carbon has a paint DSL" is itself part of the framework's pitch and the build-time hard errors are the load-bearing property. Defensible; the cost is the preprocessor and a 700 LOC visitor for the life of the framework.

Position C is what you'd pick if you don't believe high-density CPU paint is a real workload — if every app that wants flat-paint also wants GPU, in which case the canvas plugin is the right home. That's a position someone could honestly hold, but the rest of the roadmap (`07-renderer/damage-tracking.md`, `08-framework-layer/`'s perf budget) is betting against it.

But the trade-offs are real and the choice is yours. When you've decided, tell me, and I'll write the consequences across the rest of this folder, into `07-renderer/canvas-plugin-and-wgpu.md` (specifically the "what does the canvas plugin cover" section), and into `02-binary-size-and-cold-start/extract-wgpu.md` (specifically what the kernel ships for non-GPU paint).

## Open sub-questions

1. **If Position B, where does `createDrawList` live — `@carbon/runtime` or `@carbon/dsl-runtime`?** The package split decision in `keep-subset-or-kill.md`'s sub-question 2 applies. Default: `@carbon/runtime`, since the construct is no longer a DSL feature.
2. **If Position B, does the lint rule ship in `@carbon/eslint-config` or in a dedicated `@carbon/eslint-plugin-draw`?** A shared config is easier to consume; a dedicated plugin is easier to evolve. Default: shared config for v1, split if the rule grows.
3. **If Position A or B, what's the op-list versioning story when we add a primitive?** Today every new op is a DSL minor (Position A) or a runtime minor (Position B). Position B is friendlier here because adding to a TypeScript interface is incremental; adding a new keyword recognition is a visitor change.
4. **If Position C, does the canvas plugin grow a non-GPU back-end?** Apps that want flat paint without wgpu need somewhere to go. Options are a softbuffer-backed `<Canvas>` mode in the plugin, or a separate `carbon-canvas2d` plugin, or "tough, use scene graph." Default: undecided; this is a downstream question.
5. **If Position B, do we ship a codemod for the (currently nonexistent) `draw F() { }` users?** Today no app uses the keyword form, so the codemod is a no-op. As soon as anyone uses it, the codemod has to handle the labelled-statement-shaped source. Default: no codemod for v1; we'll write one if real usage emerges before the decision lands.

These can wait until the load-bearing decision is settled.
