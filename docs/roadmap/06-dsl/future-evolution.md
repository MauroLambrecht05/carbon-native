# DSL evolution at v2 and beyond

Assuming the load-bearing decision in `keep-subset-or-kill.md` lands on Option B (subset to five) — or on any other position that keeps a DSL surface at all — this file is about what happens next. The DSL exists. It ships. It has users. They're going to ask for things. What gets added at v1.1, v1.2, v2.0, v3.0, and what doesn't?

This file is a feature brief, not a CHOICE. It assumes the foundational decisions are settled and describes the discipline for evolving the surface. The discipline matters because the moment the DSL ships v1, every future addition is a compatibility bet: the more shapes we let in, the more shapes we have to support across the framework's life. The one thing every comparable framework has gotten wrong (Vue's `<script setup>`, Stencil's gradual decorator additions, MobX's tracking of decorator-spec changes, Babel macros' lifecycle) is committing to a shape before the cost of supporting it across years of evolution was visible.

The headline rule, which sets the tone for everything else: **the DSL never adds new keyword constructs that require a preprocessor. New capabilities ship as new analyses on standard TS shapes — new decorators, new function calls, new JSDoc tags, new typed-import patterns.** This is the maintenance asymmetry from `keep-subset-or-kill.md`, applied as a permanent guardrail rather than a one-time decision.

## What survives the v1 cut

Before describing how the DSL grows, name what's already in. Under the recommended Option B subset, v1 ships:

- `@needs(...)` as a TC39 decorator. Capability collection.
- `asset("./...")` as a function-call shape. Compile-time content addressing.
- `using fh = ...` as TC39 standard. Resource cleanup.
- The free-variable analysis backing worker functions, triggered by `workerFn(function f() { ... })` calls or `/** @worker */`-tagged arrows.
- Typed plugin imports from `@plugins/<name>` driven by the type-generation pipeline.

Optionally, depending on `draw-blocks-question.md`'s outcome:

- The `createDrawList(($) => { ... })` runtime API for high-density paint, plus a lint rule enforcing no-JSX, no-await, no-signal-reads inside the callback.

That's the v1 surface. Three constructs that ride on TC39-standard syntax (`@needs`, `using`, the typed imports), one that rides on a function-call shape (`asset`), one that rides on a function-call wrapper or a JSDoc tag (`workerFn` / `@worker`), and possibly one runtime API for paint. Five to six things, each one a tractable shape to maintain.

The discipline for adding to that surface is what this file describes.

## The headline rule, expanded

**Never add a new keyword construct that requires a preprocessor.** Stated more carefully: the DSL never extends the parser. Every new construct is a shape the standard TS parser already accepts. Concretely, that means new constructs ship as one of:

- A new decorator. `@trace`, `@warn-on`, `@measured`, `@boundary` — TC39 decorators that the parser already accepts. The DSL's contribution is a visitor that recognises the decorator name and does work.
- A new function call. `traceCall(...)`, `useResource(...)`, `defineEffect(...)` — standard function-call shapes. The visitor matches by callee name and does work.
- A new JSDoc tag. `/** @worker */`, `/** @capability fs:read */`, `/** @noTrace */` — JSDoc comments the parser already preserves. The visitor reads the comment AST and does work.
- A new typed-import pattern. `import { x } from "@<namespace>/<name>"` — synthetic import paths backed by generated `.d.ts` files. The visitor walks import declarations.

What's *not* allowed:

- New keywords (`trace fn x = ...`).
- New labelled-statement-style constructs (`measure: function F() { ... }`).
- New top-level forms that require a preprocessor (`$ x: signal(0)`).
- New file-format conventions (`.tsx.dsl` files with custom parsing).

The reasoning is the maintenance asymmetry from `keep-subset-or-kill.md`. New keyword constructs require either a preprocessor (which we've committed to not adding new of, per `textual-preprocessor.md`) or a parser extension (which is an engineering commitment carbon-native can't sustain). New analyses on standard TS shapes are bounded — a visitor is a few hundred LOC, snapshot-tested, portable across AST hosts.

This rule has the side effect of keeping the framework's surface composable with TypeScript's existing idioms. A user who learns React, Vue, Solid, or Stencil can read carbon-native code immediately — there's no carbon-specific syntax, only carbon-specific semantics behind standard shapes. Onboarding is cheap; the discipline for keeping it cheap is this rule.

## How v1.1 and v1.2 grow

Minor versions add new capabilities without changing existing ones. The shape of expected v1.x additions:

**New `@needs`-shape decorators for new capability kinds.** The capability set in v1 covers `fs`, `net`, `shell`, `clipboard`, `notifications`, and `plugin` (per `needs-decorator.md`'s grammar). New kinds — `audio`, `camera`, `microphone`, `bluetooth`, `usb`, `location`, `screen-capture`, `system-tray`, `accessibility`, `power-management` — get added as new categories in the existing decorator's grammar. The decorator itself doesn't change; only the closed set of recognised categories grows.

A specific case worth pulling out: capabilities that imply other capabilities, or that require structured arguments rather than path globs. `screen-capture:window:title-pattern` requires a more elaborate argument grammar than `fs:read:./assets`. The category-specific argument parser is internal to the visitor; the decorator's external surface stays `@needs("category:subject:arg")`. New categories with new argument shapes don't break old ones.

**New `asset()` variants for new asset types.** The v1 visitor handles raster images (PNG, JPEG, GIF, WebP), vector graphics (SVG), and font files (TTF, OTF, WOFF2). v1.x can grow:

- `asset("./model.glb")` for 3D model bundles consumed by the canvas plugin.
- `asset("./shader.wgsl")` for shader source consumed by the canvas plugin.
- `asset("./video.mp4")` for video assets consumed by a video plugin.
- `asset("./locale.po")` for translation bundles, already content-hashed.
- `asset("./key.pub")` for embedded public keys for offline plugin verification.

Each new type is recognised by extension + magic-byte sniff. The host registers handlers for new types via plugin contribution — the canvas plugin contributes `glb` and `wgsl` handlers, a hypothetical `carbon-video` plugin contributes `mp4`, etc. The DSL's contribution is the same: hash, dedup, bundle. The runtime side is plugin territory.

Notably, `asset()` doesn't need new syntax for these. The same `asset("./...")` call shape covers every asset kind. Growth is in the recogniser's set of accepted MIME types and in the runtime's set of handlers, not in the DSL's grammar.

**New decorator shapes for new analytical capabilities.** Beyond `@needs`, new decorators for new kinds of build-time analysis:

- `@trace("name")` — a marker decorator that the build collects into a `dist/.traces.json`. The runtime reads it and correlates trace names with span boundaries for the devtools (per `10-devtools-and-testing/`).
- `@measured` — emits cost-model annotations for the body. The build records expected complexity bounds so the lint rule can warn when a function's actual measurement exceeds its declared bound.
- `@boundary("ui" | "engine")` — explicit thread-affinity declaration. The worker boundary analysis runs against `@boundary("engine")` functions. (This is one possible v1.1 shape; alternatively, the `workerFn` wrapper stays canonical and `@boundary` ships as a stricter superset.)
- `@capability.optional("...")` — capabilities the function uses only conditionally. Listed in the lockfile as optional (the auditor sees them but the host doesn't reject the call when the capability isn't granted; instead the call returns a typed `Result.optional(unavailable)`).

Each of these is the same shape: TC39 decorator + visitor + collector. Adding one is the engineering equivalent of adding one Stencil decorator: a few hundred LOC of visitor, a few snapshot fixtures, a documentation page. Bounded scope per addition.

**New typed-import patterns for new generated namespaces.** v1 has `@plugins/<name>` for plugin commands. v1.x can grow:

- `@channels/<name>` for plugin event channels (typed signal bindings driven by plugin manifest).
- `@assets/<dir>` for directory-asset bundles, with each entry typed by name.
- `@locales/<lang>` for translation bundles, with strings typed by key.
- `@workers/<file>` for explicit worker-module imports when the lazy `workerFn` shape isn't enough.

Each is a generated `.d.ts` produced by a corresponding `carbon ... sync` command, with a Babel visitor that walks `@<namespace>/<name>` imports and contributes to the appropriate collector. Standard shape; bounded engineering cost per namespace.

## What v2 might look like

Major versions are reserved for changes that break wire format, runtime ABI, or lower-output shape — not for new constructs. Per `09-versioning.md`, a DSL major bump is required when:

- A construct's lowered output shape changes in a way the runtime can't backfill.
- A construct is removed.
- A diagnostic code is repurposed (we don't repurpose codes; old codes become reserved-but-unused).

Plausible v2 changes, each grounded in a specific evolution we can foresee:

**Optional capability sub-decorators.** `@needs.optional("camera:read")`. The runtime grants the capability if available, declares it as optional in the lockfile, and returns a typed unavailability marker if the user revoked it. Minor change to the `@needs` visitor (recognise the `.optional` member access on the decorator name) plus a runtime contract change. Possibly a v1.x feature; possibly v2 if the runtime contract is more invasive than expected.

**Extended worker IPC for streaming results.** Today's worker boundary protocol is request/reply per call. v2 could add `workerFn.streaming(function* gen() { ... })` for generators that yield multiple results. The visitor recognises the `.streaming` member access; the runtime adds a streaming wire format. This is a shape evolution, not a syntax extension.

**Typed signal namespaces from plugin manifests.** Per `08-framework-layer/`'s reactive primitives, v1 has `nativeSignal<T>(channel, initial)` as a plain typed call. v2 could expose `import { cpu, memory } from "@channels/sysinfo"` where each export is a pre-bound `Signal<...>`. The DSL contribution is the visitor for `@channels/<name>` imports, sourced from generated `.d.ts`. Bounded work.

**Decorator-based command authoring on the plugin side.** Plugins today declare commands in `plugin.toml`. v2 could let plugin authors write `@command class Sysinfo { @command cpu() { ... } }` on the Rust side via macros, with the manifest derived. This is plugin-system work, not DSL work, but the DSL consumes the resulting generated `.d.ts` the same way. Mentioned for completeness.

**Per-window capability scoping via decorator argument.** `@needs("fs:read:./assets", { scope: "main-window" })`. The lockfile tracks scope. The host enforces per-window. Visitor change is small; runtime/host change is larger. Per-window scoping is currently flagged for v2 in `_archive/00-triage-synthesis.md§2.17`; the DSL surface is the small part of that work.

**File-level versioning pragmas.** `/** @carbon-dsl 2 */` at the top of a file declaring which DSL major it expects. The build pipeline routes the file through the appropriate visitor pipeline based on the pragma. Allows mixed-version codebases during migration. Probably v2 if and only if a v2 with breaking changes ships; not needed otherwise.

What's *not* in plausible v2:

- New keyword forms (forbidden per the headline rule).
- New file formats (`.cln`, `.carbon-tsx`, `.cdsl` — none of these).
- New parser extensions.
- New preprocessor steps.
- A "framework-agnostic" mode where the DSL targets React/Vue/Svelte alongside Solid (per `_archive/00-triage-synthesis.md§2.23`, this is killed).

## What v3+ looks like

Speculation only — v3 is years out, and the right shape depends on what v1 and v2 reveal. But the discipline says:

The DSL's *surface* shouldn't grow much past v2. By v3, the framework's identity is whatever it became across v1 and v2; new capabilities ship as new plugins, new decorators within the existing pattern, new asset types within the existing pattern. The DSL's maintenance bill should plateau, not compound.

What might justify a v3 major bump:

- A wholesale move from Babel to a Carbon-native Rust transform (per `carbon-ideas/production/babel-and-modules/06-fast-babel-plugins.md`'s recommended direction). The transform's runtime contract probably differs from Babel-emitted code in subtle ways — the wire format for trace data, the layout of the generated permission lockfile, the helper helper-function signatures. A clean major bump for the port is reasonable.
- A reactive runtime change that breaks the DSL→runtime contract (per `09-versioning.md`'s rules). If `nativeSignal` changes its internal calling convention, every emitter has to update. Major bump.
- A capability-grammar change (e.g. structured arguments replacing the colon-separated string). New decorator semantics would warrant a major.

What probably does *not* justify a v3:

- New asset types (those are minor additions).
- New `@needs` categories (also minor).
- New plugin types (plugin-system territory, not DSL).

The arrow of the framework's evolution should bend toward "more features at the runtime + plugin layer, fewer at the DSL layer." The DSL is the connective tissue, not the centre of gravity.

## What "evolution discipline" means in practice

Naming the discipline as a small set of concrete rules:

**Every new construct gets a CHOICE file.** New constructs require a roadmap CHOICE document that lays out the alternatives (decorator vs JSDoc tag vs function call), shows the visitor LOC estimate, lists comparables, and ends with a question. No new construct ships without a written rationale for why the chosen shape is right. This is the same shape as the existing CHOICE files in this folder.

**Every new construct ships with a snapshot fixture.** The reference implementation's `__fixtures__/` corpus grows by one directory per construct. New diagnostics get a snapshot per case. Snapshot diffs in PRs are the easiest practical guard against accidentally breaking the DSL→runtime contract.

**Every new construct gets a diagnostic-code prefix.** Today's codes are `NDS<num>` (needs), `AST<num>` (asset), `WRK<num>` (worker), `NFN<num>` (native fn), `DRW<num>` (draw), `PRE<num>` (preprocessor). New constructs get new three-letter prefixes. Numbers don't repeat. Old codes become reserved-but-unused if the construct goes away.

**Every new construct gets a documentation page.** The pattern is a tutorial-style intro, a shape definition, a why-this-shape rationale, an implementation reference, a diagnostics table, and a list of comparables. Same shape as the per-construct files in this folder.

**Removals require a major bump and a codemod.** A construct that ships and then gets removed forces a DSL major and a `carbon dsl migrate` codemod. The codemod is shipped in the new major. Codemods are pure AST rewrites; bespoke labelled-statement-shape codemods are not allowed (because, per the headline rule, we don't have labelled-statement constructs to begin with).

**No new file formats.** carbon-native files are `.tsx`, `.ts`, `.jsx`, `.js`. No `.carbon-component`, no `.cdsl`, no `.fragment.tsx`. The framework reads the same files every other TypeScript framework reads.

**No new dependencies on stalled TC39 proposals.** Today's DSL leans on Stage-3 decorators (which are stable as of TS 5.0+) and the `using` declaration (Stage-3, supported by Babel and TS 5.2+). New constructs may not lean on Stage-1 or Stage-2 proposals. If a desired construct requires a less-mature proposal, the framework's answer is "wait for the proposal to advance" rather than "ship our own version."

These rules are the v1 discipline that, applied across the framework's life, keeps the DSL surface bounded.

## What gets killed if it ever shows up

A few patterns specifically to reject if proposed:

**A "carbon-flavoured TypeScript" mode** with new keyword forms enabled by config. (`{"dsl": "extended"}` in `carbon.config.ts` flipping on `draw F() { }` and friends.) Tempting because it preserves the spec's keyword forms as opt-in for users who want them. Rejected because it's the worst-of-both-worlds shape — we maintain two preprocessor states, two diagnostic surfaces, two documentation tracks, two snapshot fixture sets. Per the maintenance asymmetry argument, partial-preprocessor support is more expensive than full-preprocessor, not less.

**A "framework-agnostic" target** that lets the DSL emit React, Vue, Svelte, or Lit code instead of Solid. The triage killed this in `_archive/00-triage-synthesis.md§2.23`. Stays killed. The framework is Solid-only; the DSL is Solid-only.

**A "compile-time eval" feature** (`@constexpr`, partial-evaluation decorators, anything that runs user code during build). Tempting for performance but defeats the visibility property of `@needs` (capabilities visible in source) and asset() (paths visible in source). Compile-time codegen ships through `carbon plugin sync`-shaped explicit codegen passes, not through implicit eval-during-build.

**A "macro" system** where users define their own DSL extensions. Babel macros (`babel-plugin-macros`) demonstrate the cost: every consumer's macro choices become part of their build pipeline's behaviour, debugging is harder, build determinism is harder, and the framework's analytical guarantees (the lockfile is correct, the worker boundary is checked) become conditional on what macros are loaded. The DSL's surface is what the framework ships. User extension is via plugins (which run at runtime) or via TypeScript itself (which runs at build but in well-understood ways), not via macros.

**A "language server" that subsumes `tsserver`.** Tempting because we could integrate diagnostics tightly with the editor. Rejected because `tsserver` is a load-bearing piece of the TypeScript ecosystem, and users expect their IDE's TypeScript experience to come from `tsserver`. Carbon's DSL diagnostics ship as a `tsserver` plugin (per `10-devtools-and-testing/tsserver-plugin.md`) that augments rather than replaces.

## Comparables for evolution shape

The pattern across stable, long-lived framework DSLs:

**Stencil** has added decorators across years (`@Component`, `@Prop`, `@Event`, `@Method`, `@Watch`, `@Listen`, `@State`, `@Element`, `@Build`) without ever adding a new keyword form. The surface is large but bounded by the decorator pattern. Maintenance is per-decorator and predictable.

**Solid's `babel-preset-solid`** has stayed essentially unchanged in shape across versions. New JSX features ride on Solid's runtime, not on new compile-time forms. The preset's evolution is mostly bug fixes and the occasional new attribute-handling pattern.

**React Compiler** is shipping as analyses on standard React code, with directive comments (`'use memo'`, `'use no memo'`) as the only "new" surface. Meta has explicitly committed to no grammar changes for the foreseeable future. This is the maturity shape carbon-native is targeting.

**Vue's `<script setup>`** is the cautionary example. Started with three macros (`defineProps`, `defineEmits`, `defineExpose`), grew over years to a dozen-plus, each requiring compiler-team work. The surface keeps adding shapes because users keep finding things they want declarative-syntax for. Vue can sustain this because Vue has a multi-engineer compiler team. We can't.

**MobX decorators** demonstrate the cost of tying a framework to a non-standard syntax. When TC39 decorators changed shape (Stage 1 → Stage 3), MobX had to maintain both flavours simultaneously for years. The lesson: even rides-on-standard-syntax features can break when the standard evolves; rides-on-non-standard-syntax features break harder.

The pattern: **mature DSLs add features by adding more shapes within an existing pattern, not by adding new patterns.** Carbon-native's evolution discipline is to follow that shape consciously rather than discover it the hard way.

## What the user sees as the DSL grows

A specific concrete shape worth describing. A v1 carbon app might look like this:

```tsx
@needs("fs:read:./assets", "net:https://api.example.com")
import { echo } from "@plugins/my-plugin";
import { onEvent } from "@carbon/runtime";

const cpu = nativeSignal<number>("sysinfo::cpu_usage", 0);

const renderFFT = workerFn(function (samples: Float32Array): Float32Array {
  return fft(samples);
});

function Sparkline({ data, w, h }: SparklineProps) {
  return createDrawList(($) => {
    $.rect(0, 0, w, h, { fill: "#1a1a1f" });
    $.path((p) => { /* ... */ }, { stroke: "#7c5cff" });
  });
}

onEvent("my-plugin.ready", (p) => {
  console.log("plugin v", p.version);
});
```

By v2, the same app might use a few additions:

```tsx
@needs("fs:read:./assets", "net:https://api.example.com")
@needs.optional("camera:read")
@trace("auth-flow")
import { echo } from "@plugins/my-plugin";
import { cpu, memory } from "@channels/sysinfo";
import { onEvent } from "@carbon/runtime";

const renderFFT = workerFn(function (samples: Float32Array): Float32Array {
  return fft(samples);
});

function Sparkline({ data, w, h }: SparklineProps) {
  return createDrawList(($) => {
    $.rect(0, 0, w, h, { fill: "#1a1a1f" });
    $.path((p) => { /* ... */ }, { stroke: "#7c5cff" });
  });
}

onEvent("my-plugin.ready", (p) => {
  console.log("plugin v", p.version);
});
```

The differences are additive: a `@needs.optional` sub-decorator, a `@trace` decorator, typed-import from `@channels/sysinfo` replacing the manual `nativeSignal` call. No new keyword forms. No new file shapes. Every addition is the same pattern as v1.

A v3 app probably looks similar to v2 with a few more decorators and a few more typed-import namespaces. The framework's identity stabilises at v2; subsequent versions are refinements.

## Why this discipline matters

The single biggest cost a framework can take on is shipping a surface it can't sustain. Vue has a multi-engineer compiler team because `<script setup>` grew past what a single-engineer project can maintain. Stencil has a stable surface because the decorator pattern bounded growth. Solid stayed small because Solid said no to features. Each of these is a deliberate choice; each shapes the framework's eventual identity.

Carbon-native's bet, baked into this discipline, is that the framework's value doesn't come from a wide DSL surface. The differentiators are:

- A tiny kernel (`02-binary-size-and-cold-start/`).
- Capability codegen (`04-security-and-capabilities/`).
- A native plugin system (`03-plugin-system/`).
- A CPU rasterizer that's good enough by default (`07-renderer/`).
- Solid as the framework with carbon-specific augmentations (`08-framework-layer/`).

The DSL contributes one of those (`@needs` is the visible part of the capability-codegen story) but isn't the centre of any of them. Keeping the DSL surface small means the framework's evolution is dominated by runtime, plugin, and renderer work — the things that actually make carbon-native distinct. A growing DSL would slowly absorb engineering attention from the things that matter into a surface that's mostly cosmetic.

The headline rule — never add new keyword constructs that require a preprocessor; always add new analyses on standard TS shapes — is the operationalised version of "the DSL is connective tissue, not the centre."

## Open sub-questions

1. **Do we ship a public spec for "what a DSL extension looks like" so external contributors can propose?** Today the DSL is a closed-vocabulary surface; community contributions go through PRs to the framework repo. v2 might benefit from a documented "here's how to propose a new decorator or asset type" pattern. Probably yes by v1.5; not needed for v1.
2. **Where does `@trace` actually live — DSL or framework layer?** It's a build-time-collected annotation, so it belongs in the DSL collector. But the runtime side (correlating trace names with span boundaries) is framework-layer work. Default: DSL collects, framework consumes. Boundary needs to be drawn explicitly when `@trace` ships.
3. **Should we ever support user-defined `@needs` categories?** A custom plugin author who wants `@needs("audio-engine:render-thread:exclusive")` could be supported via a config-time category list. The triage rejected raw-tag-only models for the host-enforcement layer (`§2.17`); user-defined categories on the DSL side would be the same trade-off at a different layer. Default: no — keep the closed set; add categories via DSL minor bumps.
4. **What's the deprecation-and-removal cadence for constructs that turn out to be unused?** A construct that ships in v1.0 and sees zero usage in real apps should probably get removed eventually rather than maintained forever. Default: 18-month "marked deprecated" window before a major bump removes; codemods provided.
5. **Does the discipline survive contact with real users?** Probably the biggest open question. A user writing a chart-heavy app might genuinely demand `draw F() { }` keyword form back. A user writing a media-heavy app might genuinely demand new file extensions for asset types. The discipline is about saying no with explicit reasons; it's only worth the rule if the framework owners are willing to enforce it. Default: enforce it; revisit only with strong evidence the rule is wrong, not anecdotes from individual users.

These can wait. The discipline as written is what guides v1.x and v2 decisions, with revisitation reserved for genuine evidence that the trade-off has shifted.
