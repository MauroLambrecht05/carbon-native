# Choice: layer extensions on Solid, or replace Solid with Char?

This is the load-bearing decision in the framework epic. It governs three person-months of engineering, the size of the runtime package, the maintenance burden over the project's lifetime, and the answer to a question every external contributor will eventually ask: "wait, you wrote your own framework?" That last one is not technical, but it's real — adopting Solid puts carbon-native in a category ("Solid-on-Skia") that other people understand; replacing Solid moves us into a category of one ("Char-on-Skia"), which is harder to explain.

This document does not pre-decide. It lays out what each option buys, what it costs, what comparable projects have done, and where the cliffs are. When you've chosen, tell me which option, and I'll write the consequences across this folder, into `06-dsl/`'s lowering targets, and into `05-build-pipeline/`'s babel preset list.

## What "Solid is the framework" actually means today

The current shape: `runtimes/mini` imports `solid-js/universal` and constructs a renderer by passing it nine functions that talk to the engine through the FFI. Solid handles everything else — `createSignal`, `createMemo`, `createEffect`, `createRoot`, JSX compilation via `babel-preset-solid`, `untrack`, `batch`, `Show`, `For`, `Index`, `Switch`/`Match`, `Suspense`, `ErrorBoundary`, the dependency-graph kernel, the topological scheduler, the cleanup-ordering rules, the dispose semantics. Roughly 90% of what a reactive framework does, Solid is doing for us.

The remaining 10% is the part Solid wasn't designed for: scene-graph-specific things (per-style-key bind, `useBox`-shaped post-layout), thread-crossing things (plugin signals at 60+ Hz), and frame-phase things (lanes ordered relative to engine layout/paint). Those don't exist in Solid because Solid renders into the DOM, where the browser's compositor handles frame-phase ordering and where there are no plugin threads emitting signals.

The 10% is what Char (`carbon-ideas/framework/docs/`) is mostly about. The Char spec is a 13-document, ~50-page sketch of a framework that takes Solid's *shape* (push-pull invalidation, persistent graph, scope-tree lifecycle, mount-once components, JSX-as-imperative-mutation) and re-implements it from scratch with the 10% scene-graph awareness baked in from the start. It is a coherent design — every piece of it makes sense for what carbon-native is. It's also approximately 3000–5000 lines of TypeScript before tests, six docs of design before code, and an open commitment to maintain a framework instead of consuming one.

The choice is whether the 10% delta is worth the 90% rebuild.

## Option A: layer extensions on Solid (the working hypothesis)

Ship a package — call it `solid-carbon-runtime` for now, the final name is a sub-question — that depends on `solid-js` as a peer dependency, re-exports the entirety of Solid's surface for compatibility, and adds carbon-specific extensions on top. The extensions:

- **Lane-aware effect scheduling.** A `createEffect(fn, { lane: "post-layout" })` wrapper that intercepts the effect-creation path, tags the effect with a lane, and arranges for the carbon scheduler — a small piece of code that sits between Solid's effect queue and the host's vsync — to drain effects in lane order at the right frame phase. Solid's own scheduler is preserved underneath; we add a layer above it that re-orders.
- **`bindStyle` per-key.** A custom JSX-binding helper that, when applied to a `style` prop, walks the style object and opens one effect per key. This bypasses Solid's default whole-object setter behaviour for the `style` attribute. Implemented in the carbon side of the JSX runtime.
- **`nativeSignal` with coalesce policy.** A primitive that creates a Solid signal, subscribes it to a host channel via the plugin ABI, and routes incoming values through a coalesce slot keyed by channel name. The signal itself is a vanilla Solid signal; the bridge is what's new. Coalescing happens in the carbon scheduler before Solid's effects drain.
- **`useBox` post-layout.** A primitive that creates a Solid signal, registers it with the renderer's "give me this node's measured box" hook, and writes into the signal at the end of each layout pass. Reads are tracked by Solid normally; what's carbon-specific is *when the value gets written* (post-layout, not post-write).
- **Scope-tree generality.** `frameScope`, `passScope`, `gestureScope` — three additional scope types beyond Solid's `createRoot` / component scope. Implemented as wrappers around `createRoot` with custom dispose triggers.
- **Per-style-key bind cooperation with Babel.** The carbon babel preset emits style bindings in a shape `bindStyle` can detect; Solid's preset emits them as one whole-object call. Implemented by adding a small visitor pass *after* `babel-preset-solid`.

Estimated size: 1000–1500 lines of TypeScript for the extensions, plus the 200-line custom universal renderer that already exists. Total `solid-carbon-runtime` package: under 2000 lines.

**What this buys:**

- Solid's dependency-graph kernel, which has been hardened for four years across thousands of production apps, comes for free. We don't re-implement push-pull invalidation. We don't re-implement diamond-glitch resolution. We don't re-implement cleanup-ordering (which is genuinely tricky). We don't re-implement equality short-circuiting.
- Solid's compile-time JSX rewriting (`babel-preset-solid`) handles the bulk of the transform work. The bulk of "make `<View x={signal()}>` work" is already done.
- Solid's ecosystem comes along for the ride. `solid-router`, `solid-primitives`, third-party Solid components (where they don't touch the DOM) work without modification. This is the same observation as react-three-fiber: if your framework's rendering target *isn't* the DOM but the framework itself doesn't know that, you get the framework's ecosystem in exchange for accepting that some of it won't work.
- Migration cost is zero. We're already running on this stack.
- Engineering time goes to the 10% delta, not the 90% rebuild. The 10% is also where carbon's value is — frame phasing, plugin coalescing, scene-graph specificity. We're investing where the differentiation is.
- Solid 2.x, if it ever ships, is someone else's design problem until we choose to migrate. We get five years of "Solid stays stable" for free.

**What this costs:**

- We carry Solid's binary cost. After tree-shaking, Solid contributes about 20 KB of JS to a typical bundle. As QuickJS bytecode, that drops to roughly 12–15 KB. That's not nothing — the bytecode budget per app is small — but it's a single-digit percentage of a typical bundle. Not a deal-breaker.
- We can't re-shape Solid's primitives. If we want `signal(0)` (one accessor with `.set` attached) instead of Solid's `[get, set]` tuple, we'd have to re-export with a wrapper, and the underlying type signatures still leak. The Char spec strongly prefers the single-accessor shape, citing read-frequency vs write-frequency. With Solid we either accept the tuple form, ship a wrapper that costs a closure per signal, or ship two parallel APIs.
- The lane-aware scheduling has to interpose on Solid's effect-creation path. Solid's `createEffect` is straightforward to wrap, but the *internal* effects Solid creates for control-flow components (`<Show>`, `<For>`) are not exposed; their effects always go to the default lane. In practice this is fine — control-flow effects are infrequent and short-running — but it means "every effect lands in the right lane" is a claim with an asterisk.
- Solid's scheduler is microtask-driven by default. Our carbon scheduler runs effect drains at frame start (vsync-aligned). To bridge them, we patch Solid's `setEffectQueue` (an internal in 1.x; partially exposed in some versions) or we wrap `createEffect` to insert into our own queue and never call Solid's scheduler at all. The latter is safer but means we re-implement parts of Solid's batching logic. The seam is real and a little fragile.
- We can't make `signal.set` defer effects without breaking Solid's contract. Solid effects fire synchronously on write; our scheduler wants them deferred to next frame. The bridge is to intercept the write path, but Solid's writes are direct — they don't go through a function we can hook. This means *carbon-extension effects* are deferred but *raw Solid effects* fire synchronously. Two semantics in one runtime; documentable but a sharp edge.
- "We use Solid" is a story; "we use Solid plus extensions" is harder to explain. External contributors who know Solid open our codebase and find half-Solid, half-something-else. The cognitive overhead is real.

## Option B: replace Solid with Char (purpose-built)

Build the framework spec'd in `carbon-ideas/framework/docs/` from scratch. ~3000–5000 lines of TypeScript implementing: signal/derive/effect with push-pull invalidation, generation-counter validation, per-frame scheduler with lanes, scope tree (app/component/frame/pass/gesture), JSX runtime with mount-once semantics, control-flow primitives (`<Show>`, `<Switch>`, `<Match>`, `<For>`, `<Index>`, `<Suspense>`, `<ErrorBoundary>`), bind layer with per-style-key effects, native-signal bridge with coalesce policies, `useBox`/`useMeasured`, opt-in proxy store with leaf-granular tracking, `flushSync`, error-boundary semantics with scope-tagging.

Plus its own babel preset (`babel-preset-char`) replacing `babel-preset-solid`, which means re-implementing the JSX-to-reactive-accessor transform — that's another ~800 lines of Babel visitor code. Plus tests — a credible test suite for a reactive kernel is at minimum 1000 lines, plausibly 3000.

Total: 5000–9000 lines of new code, replacing 30 KB of Solid (which is itself battle-tested over four years). Estimated effort: **3 person-months for an experienced framework engineer who knows the Solid playbook well**, plus another 2–3 months of stabilisation as production apps shake out edge cases. So 5–6 person-months realistic, end-to-end.

**What this buys:**

- Every primitive is shaped exactly for our use case. `signal(0)` returns one accessor with `.set`, not a tuple. Effects defer to the scheduler by default — no synchronous-on-write surprise. `bindStyle` per-key is in the bind layer, not bolted on. Lane awareness is in the kernel, not a wrapper. Scope tree generality (frame/pass/gesture) is in the kernel.
- Performance is potentially better. The Char spec proposes lowering signals to integer IDs at Babel time, with the kernel storing them in a `SlotMap`. Effect operations become array-indexed lookups. This is a 2-3× win on the reactive hot path per `carbon-ideas/features/performance/07-reactivity-and-scheduling.md` — though that win only shows up if QuickJS is on the hot path, which Bet 3 in `00-the-frame/the-five-load-bearing-bets.md` claims it isn't.
- We own the upgrade path. If we want to add a new lane or a new scope type, we change one file; we don't have to figure out how to interpose on Solid's internals.
- The story is clean. "We wrote a framework for a Skia scene-graph" is a more interesting story than "we use Solid with some extensions." For some audiences (other framework authors, Hacker News, the kind of developer who'd otherwise pick Slint) this is real.
- The DSL's lowering targets are ours to shape. `native signal cpu = sysinfo::cpu_usage` lowers into a call we own; we can change the call shape without coordinating with Solid. Today the DSL targets a hybrid (Solid for some constructs, our extensions for others); under Char everything lowers consistently.
- Devtools integration is ours to design. We can ship a reactivity-graph viewer (per `10-devtools-and-testing/`) that knows our internal data structures intimately, instead of trying to extract Solid's graph through whatever introspection points Solid provides.
- We can hold the line on opinionated APIs that Solid has historical reasons not to. Char's spec rejects `createMutable` (too easy to leak intent), forbids direct `state.foo.bar = x` writes on stores, accepts a single-accessor shape for signals, drops `createResource` in favour of native-signal-shaped async patterns. Each of these is a defensible call that we can't make through Solid's surface.

**What this costs:**

- 3-6 person-months of senior engineer time. That's the headline number, and it should hurt; that time isn't spent on the renderer, the plugin system, the build pipeline, the security story, or the documentation. It's spent on a thing that already exists, even if not perfectly shaped for us.
- Re-implementation risk. Solid's dependency-graph kernel has subtle correctness issues that took years to flush out. Diamond glitches. Cleanup-ordering with mid-effect reads. Equality short-circuiting interacting with `untrack`. Async-effect cancellation with stale-resolution races. Each one has a regression test in Solid's repo because each one was an actual bug found in real apps. We will reproduce some of them. Probably most of them.
- We lose Solid's ecosystem. `solid-router` doesn't work without modification. `solid-primitives` doesn't work without modification. Third-party Solid components don't work. The cost depends on how much of the ecosystem we'd have used; for a tiny native desktop framework, much of Solid's web-flavoured ecosystem isn't relevant anyway. But anyone who comes to us from a Solid background loses their Lego set.
- We commit to a reactive kernel as a maintenance burden, indefinitely. Bug reports against the kernel will land on us. Performance issues will land on us. CVEs are unlikely (it's pure JS) but every breaking change in Solid's spec we don't track is technical debt.
- Babel preset divergence. `babel-preset-char` is an additional thing to maintain. If a Solid user's existing JSX patterns don't transform identically under our preset, we have a "looks like Solid, isn't quite" debugging problem.
- The naming and ecosystem problem. "Char" as a name is fine internally; externally it's another framework people have to evaluate. Yet another reactive framework is a low-energy pitch. "We use Solid" is an immediate adopt-or-not decision; "we built Char" requires the developer to read another spec.
- We pay the cost of making decisions Solid already made. Push-pull vs pull-pull? Topological vs generation-counter? `equals` semantics? Async-effect cancellation? Each one has an answer in the Char spec, but the answers are sketches and not battle-tested. The first six months of Char are going to be "oh, this is why Solid did it that way."

## Option C: hybrid (build Char incrementally; ship extensions on Solid until parity)

This is the path neither the Char spec nor the layer-on-Solid working hypothesis names. Ship the lane-aware scheduler, cross-thread signals, `bindStyle` per-key, `useBox`, and the scope tree as extensions on Solid (Option A). When that's stable, fork it: keep the extensions, swap the underlying kernel from Solid's to a Char-shaped kernel that implements the same external API but in a way that lets us re-shape primitives, lower signals to integer IDs, and unify the seam between scheduler and reactive kernel.

The payoff is incremental. Each step ships value. We don't take 6 months in the middle of v1 to rewrite a framework; we take 2-3 weeks to ship the extensions, then revisit "should we replace Solid" once we have data on how often we hit the seam friction Option A creates.

**What this buys:**

- Lowest-risk path. Any pivot that costs 6 months of engineering is high-risk because we don't know the shape of the next 6 months ahead of time. Option C lets the data inform the decision.
- v1.0 ships on Solid+extensions. Char becomes v2 territory if it happens at all.
- We get to see whether the seams in Option A are real friction or merely theoretical. Today they're theoretical — we haven't built the lane wrapper, so we don't know how brittle it is. After 3 months on the extensions, we know.
- If Solid stays adequate, we never replace it and save the 6 months. If Solid becomes a real bottleneck, we already have the extensions designed and just need to swap the kernel.

**What this costs:**

- Optionality has a price. Designing extensions to potentially-be-rebased on a different kernel later forces us to keep boundaries clean, which is good discipline but costs initial design time.
- We delay the "purpose-built framework" story until v2. For the audience that wanted that story, v1.0 is "Solid + extensions," which is fine but less pitchable.
- "Migrate to Char in v2" sounds like work that will get deprioritised forever once shipping. Optionality preserved is often optionality forfeited.

## What comparable projects have done

**react-three-fiber** is a custom Reconciler over react-reconciler. They didn't fork React; they wrote a host config. ~1000 lines, ten years of maintenance has been fine. They have a Solid analogue (solid-three) that's a Solid universal renderer, ~150 lines. Both work. Neither was rewritten.

**NodeGUI** ships React via react-reconciler host config and Vue via createRenderer. Each adapter is a few hundred lines. They didn't replace React or Vue; they layered.

**Lynx** (ByteDance, OSS March 2025) replaced React entirely with their own runtime ("ReactLynx") tightly coupled to their PrimJS engine. The motivation was performance — they ship across hundreds of millions of devices and an order of magnitude on the reactive hot path is real money. They had the engineering budget. Carbon does not.

**Hippy** (Tencent) ships @hippy/react (react-reconciler host config) and @hippy/vue (createRenderer adapter). They layered.

**Kraken** (Alibaba, archived) tried to ship a full DOM-on-Flutter and burned years on it. They didn't replace React; they faked enough DOM that React thought it was running on Chromium. Different shape from Char (Char doesn't try to fake the DOM), but a cautionary tale about how much "we'll re-implement what the framework expects" actually costs.

**Svelte 5** introduced runes (signal-shaped reactivity) replacing the older reactive declarations. The migration broke Svelte's own apps; the rewrite of the kernel took the Svelte team most of a year of focused work. That's instructive: even a team that wrote the original kernel needed a year to replace it. A new team starting fresh on a similar-shape replacement is unlikely to ship in less time.

**Vue 3** rewrote the reactivity system from Vue 2's `Object.defineProperty`-based to Proxy-based. Took the Vue team ~18 months end to end. The benefit was clear and the team had the budget. Even so it was costly.

**SolidJS itself** has been on 1.x since 2021. Major-version churn has been minimal. "Solid is stable" is currently true.

The pattern: **frameworks rarely get replaced by adapter-using projects, even when the adapter wraps something imperfect**. Replacement happens when (a) the team has the budget, (b) the perf delta is real money, and (c) the existing framework can't be extended cleanly. Carbon is currently 0 of 3 — small team, perf is dominated by layout/paint not reactivity, and Solid extends cleanly enough for the use cases on the table.

## What the source material says

The Char spec (`carbon-ideas/framework/docs/00-12`) is a 13-document, ~50-page sketch of a purpose-built framework. It's coherent. It's well-thought-out. But it's a *spec without an implementation*. There is `framework/core/src/` in `carbon-ideas/`, but checking that folder reveals scaffolding only — types and stub function signatures, no real algorithm code. Char has been designed but never built.

The triage synthesis archive (`_archive/00-triage-synthesis.md§2.7, §FRAME-1`) lands on Option A — layer extensions on Solid, cherry-pick the five wins. The argument: Char is 3-6 person-months for a 10-20% delta, and the dependency-graph kernel that Solid has matured for years is the wrong place to take regression risk. The five wins called out:

1. Lane-aware scheduler integration.
2. Per-style-key `bindStyle`.
3. `useBox` / `useMeasured` post-layout signal pattern.
4. `nativeSignal` with `latest`/`all`/`throttle` coalesce policies.
5. Scope-tree generality (frameScope, passScope, gestureScope).

`carbon-ideas/features/performance/07-reactivity-and-scheduling.md` proposes lowering signals to integer IDs at Babel time, claiming a 2-3× win on the reactive hot path. That win is only realised if QuickJS is on the hot path, which `00-the-frame/the-five-load-bearing-bets.md` Bet 3 claims it isn't. The same doc lists "Skip React's transition lane" as a recommendation, but the lane discussion otherwise applies to either Solid+wrapper or Char.

`carbon-ideas/features/architecture/06-reactivity-and-scheduling.md§D-051` lands on "fine-grained signals, Solid-derived API. Flips never." That's a pin: the *shape* is settled. The *implementation* — which is the Char-vs-Solid question — that file leaves implicit.

The DSL docs (`carbon-ideas/framework/docs/12-dsl-integration.md`) describe DSL constructs lowering into framework-layer calls; the names of those calls are described in Char-flavoured terms (`signal`, `derive`, `effect`, `nativeSignal`, `<Draw>`). Mapping them to Solid is mechanical: `signal` → `createSignal` (with a wrapper that flattens the tuple), `derive` → `createMemo`, `effect` → `createEffect`, `nativeSignal` → carbon-extension primitive layered on `createSignal`. The DSL doesn't fundamentally care which kernel is underneath as long as the names line up.

## The question for you

Stripping the noise:

**Is the 10% scene-graph specificity worth 3-6 person-months of rebuild?**

If yes → Option B. The story is cleaner, the primitives are shaped right, the seams are gone. You're paying with engineering time you could be spending on the renderer (`07-`), the security story (`04-`), or the dev-loop polish (`05-`). If you have the budget, Char is the better long-term framework for what carbon-native is.

If no → Option A. You ship in 2-3 weeks of extension work instead of 6 months of framework work. You inherit Solid's bug-tail and ecosystem. You explain "Solid + extensions" to external contributors instead of "we wrote a framework." The seams between Solid's defaults and our extensions are the cost of admission.

If unsure → Option C. Ship Option A first; revisit replacing the kernel after v1.0 with real production data. The risk is "we'll never get back to it"; the upside is you don't burn 6 months on a speculative replacement.

## Prior-art summary by precedent

If you index this decision by which other project's framework story you want to match:

- **Match react-three-fiber, solid-three, NodeGUI, Hippy** → Option A. Layer on the existing framework. The most common path; hardly any precedent for replacement among adapter-shaped projects.
- **Match Lynx, Kraken, Svelte 5 runes rewrite** → Option B. Replace. Each of those had the budget; each took 1+ year to ship.
- **Match Vue 3's proxy-rewrite path** → Option C, sort of. Ship layered, replace the kernel later when you have data. Vue did this with a much larger team budget than carbon has.

## My recommendation if you want one

You said don't choose for you, so I won't. But where I'd lean: **Option A with a Char-shaped roadmap held in reserve**.

The case for A is the budget argument: 3-6 person-months is real time we don't have if we want v1.0 in a reasonable horizon. Solid is stable, the extensions are small, the ecosystem comes for free, and the perf claim for Char is contingent on QuickJS being on the hot path which our load-bearing bet claims it isn't.

The case against B is not that B is wrong design — Char is genuinely well-shaped for our use case — but that B's win is asymmetric: we pay 6 months of certain cost to potentially avoid 6 weeks of seam friction. The math is unfavourable unless we're confident the friction is worse than projected.

C is what you do if you can't decide. C usually means A in practice, because v2 framework rewrites tend to slip indefinitely once v1 is shipping.

If we had a senior framework engineer on the team specifically excited about kernel design, I'd flip to B. Without that specific person, A is the boring right answer.

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. **If A: what's the package boundary?** Is `solid-carbon-runtime` a separate package, or part of `@carbon/runtime`? Does `@carbon/runtime` export Solid's primitives as-is, or wrap them?
2. **If A: how do we name things?** `signal` (Char shape) wraps `createSignal` (Solid shape)? Or do we keep Solid's names and tell developers "you're using Solid, with these additional carbon-prefixed extensions"?
3. **If B: who builds it, and during what window?** This is a 3-6 person-month project with risk. It can't run in parallel with the kernel-extraction work in `02-` because both need engineering attention. Sequencing matters.
4. **If B: how do we communicate the migration to early adopters?** v0.1 → v1.0 with a framework swap mid-flight has churn-cost.
5. **If C: what's the trigger for the kernel swap?** "When Solid hurts" is too vague; we should have a measurable trigger ("if reactive overhead exceeds 30% of frame budget on benchmarks X/Y/Z, swap kernel"). Otherwise we never do it.
6. **For all options: what's the devtools story?** `10-devtools-and-testing/reactivity-graph.md` cares which kernel is underneath. Solid has its own devtools-protocol (which doesn't quite fit our embedded-engine model); a Char kernel lets us design our own, but that's more work.

These can wait until you've picked A, B, or C.
