# 08 — Framework layer

The framework layer is the stretch of code that sits between the developer's `.tsx` file and the kernel's scene graph. It owns reactivity (signals, derives, effects, scheduling), mounting (turning JSX into engine nodes), control flow (`<Show>`, `<For>`), lifecycle (`onMount`, `onCleanup`, scope management), and the bind-layer that translates a reactive prop expression into a single FFI write per change. It does not own the renderer (`07-renderer/`), it does not own the build pipeline (`05-build-pipeline/`), and it does not own the DSL (`06-dsl/`). Those three epics each touch the framework layer at one boundary; the framework layer is the thing in the middle that coordinates them.

The headline question of this epic is single-sentence: **do we layer extensions on top of Solid, or do we replace Solid with a purpose-built reactive system written for our scene-graph?** That question lives in `solid-vs-char-decision.md` and it does not pre-decide. Every other file in this epic is written under the assumption that the layer-on-Solid answer is the chosen one — because if the answer flips to "replace Solid," half the files in this folder become obsolete and the other half become much larger. We chose to write the cheaper-default version of the roadmap and let you flip it if you decide to flip.

## What carbon-native uses today

Solid is the framework. Specifically, the `solid-js/universal` renderer — Solid's official escape hatch for non-DOM environments — produces an instance of Solid wired into a custom set of host functions. Those host functions live inside `runtimes/mini` and call across FFI into the Rust scene graph. The shape is exactly what Solid is designed to support: nine small functions (`createElement`, `createTextNode`, `isTextNode`, `replaceText`, `insertNode`, `removeNode`, `setProperty`, `getParentNode`, `getFirstChild`, `getNextSibling`) and Solid drives everything else. This is the same interface react-three-fiber uses for three.js, the same shape react-pdf uses for PDFs, the same shape NodeGUI uses for Qt. It is a well-trodden path.

The `00-the-frame/what-we-are.md` document settles the *shape* — fine-grained reactivity, no virtual DOM — without settling the *implementation*. The shape is non-negotiable: a virtual-DOM framework like React would force us to compute a virtual tree, diff it, and translate the diff into scene-graph mutations, which is the wrong shape for a tiny CPU rasterizer that already has damage tracking. Fine-grained reactivity collapses N writes to N FFI calls without a diff in between, and that's the architectural fit. But "fine-grained reactivity" describes Solid, MobX, Vue 3's `ref`, Svelte 5's runes, and the spec sketched in `carbon-ideas/framework/docs/` — five legitimate implementations. The choice between them is what `solid-vs-char-decision.md` is about.

## What this epic covers

Concretely, this epic owns six pieces of work, each of which has a feature brief in this folder:

- **Lane-aware scheduling.** Solid's effect scheduler is not lane-aware — every effect runs in one queue, drained on the next microtask after a write. Char's spec calls for five lanes (`input`, `normal`, `layout`, `post-layout`, `idle`) with a defined ordering relative to the engine's layout and paint passes. The benefit is correctness (a `useBox` consumer reads measured geometry *after* layout, never before) and predictable performance under load. The work is to add a wrapper layer over Solid's scheduler that exposes lanes without rewriting the dependency-graph kernel that Solid has matured for years. See `lane-aware-scheduler.md`.

- **Cross-thread signals with coalescing.** Plugins run on their own threads. A sysinfo plugin sampling CPU at 60 Hz produces 60 signal updates per second; an audio plugin at 1 kHz produces a thousand per second. The current path either drops most of them or floods the JS heap. The new path is an MPSC queue + atomic cell per cross-thread signal, drained at frame start with a coalesce policy chosen at the bridge (`latest`, `all`, `throttle`). See `cross-thread-signals.md`.

- **Per-style-key bind layer.** `bindStyle(node, "color", () => signal())` opens one effect per style key, so editing one key doesn't re-run the effects for the others. This is Char's `bindStyle` win — it makes "fine-grained" actually fine-grained at the FFI seam. See `style-bind-layer.md`.

- **The multi-framework promise question.** The proposal in `carbon-ideas/findings/03-domless-react-native-bindings.md` is to ship DOM-less adapters for React, Vue, Svelte, Preact, and Lit so that any of those frameworks can target the kernel. It's a coherent proposal — Lynx and Hippy do exactly that. The rejection logic is in `multi-framework-promise.md`. The default is no; the file is laid out so you can disagree.

- **Reactive primitives and how the Char-spec extras compose with Solid's existing primitives.** `useBox` post-layout pattern, opt-in proxy stores with leaf-granular tracking, `flushSync` for tests, scope-tree generality. Each of these is small individually; collectively they're the carbon-specific authoring surface that sits on top of Solid. See `reactive-primitives.md`.

- **The big question** — `solid-vs-char-decision.md`. This file does not decide; it lays out what Char buys, what it costs, and what the realistic shape of "Solid with extensions" is. Read this first.

## What this epic does NOT cover

- **The renderer.** The bind layer calls into engine setters; what those setters do (paint, layout, damage tracking, text shaping) is `07-renderer/`. The framework layer is the thing that *decides when* to call them and *what to call them with*; it does not own the implementation behind them.

- **The build pipeline.** Babel transforms — including the `babel-preset-solid` that compiles JSX to reactive accessors, plus the carbon-specific DSL preset that lowers `native signal` and `draw` blocks — live in `05-build-pipeline/`. The framework layer consumes the *output* of those transforms (it provides `signal`, `effect`, `nativeSignal`, the `jsx-runtime`); it does not own the transforms themselves.

- **The DSL.** `native fn`, `native signal`, `draw`, `on`, `@needs`, `using` — all of those are DSL constructs that lower into framework-layer calls. The framework layer is what they lower *into*, not where they're defined. The DSL is `06-dsl/`.

- **The plugin runtime.** Plugins emit events on host channels; cross-thread signals consume those channels. The plugin ABI, plugin lifecycle, and plugin loader all live in `03-plugin-system/`. Cross-thread signals are the consumer side; the producer side is the plugin epic.

- **The renderer's accessibility integration.** AccessKit ride-along is `07-renderer/accesskit-strategy.md`. The framework's contribution is tagging components with semantic role/name/state via JSX props; the actual AccessKit tree-construction is renderer side.

## Files in this epic

The reading order, if you've not thought about this before:

1. **`solid-vs-char-decision.md`** — the load-bearing CHOICE. Do we layer or replace? Read this first; everything else assumes "layer" as the working hypothesis.
2. **`reactive-primitives.md`** — the carbon-flavoured primitives that sit on top of Solid. The shape of `signal`, `derive`, `effect`, `useBox`, `createStore`, `flushSync`. What stays from Solid as-is, what gets extended, what gets renamed for clarity.
3. **`lane-aware-scheduler.md`** — the scheduling change. Five lanes, frame-phase ordering, coalescing slot, starvation prevention. Connects to `02-binary-size-and-cold-start/tracy-instrumentation.md` for the frame-zone visibility we need to verify the lanes actually do what they claim.
4. **`cross-thread-signals.md`** — the bridge from plugin threads to UI thread. MPSC + atomic cell, coalesce policies, suspense-on-first-value. Connects to `03-plugin-system/` for the producer side.
5. **`style-bind-layer.md`** — `bindStyle` per-key splitting. Small file but a real win; the carbon-specific shape of fine-grained that "fine-grained" implies.
6. **`multi-framework-promise.md`** — the explicit rejection of React/Vue/Svelte/Preact/Lit adapters, with the door left open for you to disagree. ~5000 LOC + observers + DOM shim is the real number we'd be committing to. Solid-only is the default.

## Status snapshot

What works today:
- Solid 1.x via `solid-js/universal` mounts JSX into the scene graph.
- The basic primitives (`createSignal`, `createMemo`, `createEffect`, `createRoot`) work as documented.
- The `babel-preset-solid` transform compiles JSX correctly.
- Effects fire synchronously on signal write (Solid's default).

What does not work today:
- Lane-aware scheduling. There is one effect queue, drained on microtask. No `post-layout` lane, so `useBox`-style measured-geometry consumers have no defined ordering relative to layout passes.
- Cross-thread signals. Plugin events arrive on the main thread but flood the queue when high-frequency; no coalescing.
- `bindStyle` per-key splitting. Style is set as one whole-object write; changing any key re-evaluates the whole object. (This is a custom-renderer concern; Solid's universal renderer doesn't impose a shape.)
- `useBox`. There is no measured-geometry primitive at the framework layer.
- Scope tree beyond component-scope. `frameScope`, `passScope`, `gestureScope` don't exist; everything is component-scoped.
- Opt-in proxy store at the framework layer. Solid's `createStore` exists but isn't carbon-tuned.

What's deliberately not on the list:
- A purpose-built reactive kernel replacing Solid's. That is the open question in `solid-vs-char-decision.md`. Until it lands as a yes, we layer.
- Multi-framework adapters. Default no.

## What v1.0 success looks like

A developer writing a carbon-native app uses Solid's primitives (`createSignal`, `createMemo`, `createEffect`) for the parts of state management that look like a normal Solid app. They use carbon-extensions (`useBox`, `nativeSignal` with coalesce policy, `bindStyle` per-key splitting, the lane parameter on `createEffect`) for the parts that touch the engine, plugins, or layout. They never know whether what they're using is Solid or carbon-extension; the package is `@carbon/runtime`, the imports are flat, and the documentation describes the surface as one thing.

The package `solid-carbon-runtime` (working name) is around 1000–1500 lines of TypeScript that wraps `solid-js/universal` plus the extensions. It depends on Solid (peer dependency) and exposes Solid's primitives transitively for free. If a developer wants to drop into raw Solid, they can; nothing is hidden behind a wall.

The framework layer is not the bottleneck for v1.0 perf. With Solid as the kernel and carbon-extensions on top, the frame budget is owned by layout (Taffy), paint (tiny-skia), and text shaping. The framework layer's contribution to a steady-state frame is in the dozens-of-microseconds range — small relative to the 16 ms frame budget, large enough that the coalescing and lane work matter at the margin.

## Cross-epic dependencies

- `02-binary-size-and-cold-start/tracy-instrumentation.md` — the lane-aware scheduler needs Tracy zones to verify that lanes drain in the right order and that the post-layout lane fires after Taffy. Without Tracy, "we have lanes" is just a claim.
- `03-plugin-system/abi-design.md` — cross-thread signals consume host channels declared at the plugin ABI. The shape of `host.listen(channel, ...)` is settled there, not here; the framework layer is the consumer.
- `05-build-pipeline/babel-preset.md` — `bindStyle` per-key splitting requires the JSX transform to identify which style props are reactive and which are inert. That's a Babel-pass concern; this epic specifies what `bindStyle` does once Babel hands it the right shape.
- `06-dsl/` — `native signal` and `draw` blocks lower into framework-layer calls. The names of those calls are the contract between this epic and the DSL.
- `07-renderer/text-shaping.md` and `07-renderer/accesskit-strategy.md` — the bind layer writes into setters that the renderer implements. AccessKit ride-along happens at commit time, downstream of the framework's effect drain.
- `10-devtools-and-testing/reactivity-graph.md` — devtools wants to inspect the reactive graph (signals, derives, effects, scope tree). Whatever framework we land on has to expose that introspection somehow; Solid's devtools-protocol is one option, a custom one is another.

## Reading order

If you're trying to make the load-bearing decision, read `solid-vs-char-decision.md` first. Then `reactive-primitives.md` to see what the on-top extensions look like, since those define what we'd lose by not having them. Then the three feature briefs (`lane-aware-scheduler.md`, `cross-thread-signals.md`, `style-bind-layer.md`) which together define what carbon adds to Solid. Then `multi-framework-promise.md` last, because it's a rejection rather than a feature, and reading it before the rest gives the wrong impression of what this epic is about.

If you want a thirty-minute summary: skim `solid-vs-char-decision.md`'s prelude, `lane-aware-scheduler.md`'s frame-phase diagram, and `cross-thread-signals.md`'s coalescing-policy table. That's the spine. The rest is filling in.

## Open sub-questions

These are open across the epic, not specific to one file. Each one is touched in the most relevant feature brief, but listing them here helps see the shape:

1. **Does Solid's effect scheduler tolerate lane interception cleanly, or does the wrapper end up duplicating the queue logic?** This is the load-bearing technical question of the layer-on-Solid choice. Until we prototype, we don't know whether the wrapper is 200 lines or 2000.

2. **What is the package name and shape?** `@carbon/runtime`? `@carbon/char`? `solid-carbon-runtime`? Whether the runtime *is* the framework or *wraps* a framework is a naming question that affects how developers think about what they're using.

3. **How do we expose the choice between Solid-only and Solid-plus-extensions?** Is the extension package always pulled in, or opt-in? The current default leans always-pulled because the extensions are small and the cost of opting out is "you don't get `useBox`"; explicit opt-out reduces accidental dependency on extension features.

4. **Devtools coupling.** Solid has its own devtools extension for browsers; we don't run in a browser. What does the carbon devtools see? Solid's internal graph, our extension graph, both? `10-devtools-and-testing/` covers the wire protocol, but the framework-side instrumentation is undecided.

5. **Versioning.** If we layer on Solid, we pin Solid at `^1.x` and ride its releases. Solid has been on 1.x since 2021 with no major-version churn announced. That's the bet — Solid stays stable. If Solid 2.x lands and breaks things, we have a migration to do that we wouldn't have if we'd built our own kernel. That's the reverse-bet hidden inside the layer-on-Solid choice.

These are open until you make calls in the relevant files. Most of them resolve once `solid-vs-char-decision.md` resolves.
