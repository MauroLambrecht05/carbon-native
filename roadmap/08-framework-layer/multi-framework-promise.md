# Choice: do we ship DOM-less React/Vue/Svelte/Preact/Lit adapters?

This file is a CHOICE with a strong default: **no.** The default is laid out below, with the rejection logic spelled out so that you can disagree if you want to. If you decide to flip to "yes, ship the multi-framework promise," the file lists what that commits us to. Whatever you decide, this file is where the consequence gets recorded.

The proposal lives in `carbon-ideas/findings/03-domless-react-native-bindings.md`. It is a serious, well-engineered piece of work — the author identified a real architectural pattern (host-config adapters), surveyed prior art across React Native, NodeGUI, Lynx, Hippy, and Kraken, and designed a layered architecture that genuinely works. The five-framework adapter set (React via react-reconciler, Vue via createRenderer, Svelte via compile-target patch, Preact via DOM shim, Lit via Shadow DOM emulation) totals around 5000 lines of glue plus a 1500-line DOM shim plus implementations of ResizeObserver, MutationObserver, and IntersectionObserver. The proposal claims this is enough to clear ~80% of real-world apps. The proposal is technically correct — Lynx and Hippy have shipped exactly this shape at scale.

What the proposal doesn't reckon with — and what this file is about — is whether shipping that shape is the right thing for *carbon-native*. The architectural argument for picking one framework axis is in `00-the-frame/what-we-are-not.md`, and it's load-bearing for the whole project. The marketing argument for narrow scope is in `00-the-frame/what-we-are.md`. The engineering argument for not adding 6-12 person-months of work to v1 is implicit in every other epic's effort estimates competing for the same engineering budget.

Each of those arguments could be wrong in isolation. Together they form the default. The default is no. Read on for why, and for the path back to yes if the arguments don't convince you.

## What the proposal is asking us to commit to

The proposal's architecture, summarized from `findings/03`:

```
   user app code (React / Vue / Solid / Preact / Svelte / Lit)
                         │
   ┌────────────────────────────────────────────┐
   │  framework adapters (~5000 LOC total)      │
   │   carbon-react   = react-reconciler        │
   │   carbon-vue     = createRenderer          │
   │   carbon-solid   = solid-js/universal      │
   │   carbon-svelte  = patched internals       │
   │   carbon-preact  = via DOM shim            │
   │   carbon-lit     = Shadow DOM emulation    │
   └────────────────────────────────────────────┘
                         │
   ┌────────────────────────────────────────────┐
   │  DOM shim (~1500 LOC, opt-in)              │
   │   Element / Node / Document / Event        │
   │   ResizeObserver / MutationObserver        │
   │   IntersectionObserver / DOMRect           │
   └────────────────────────────────────────────┘
                         │
   ┌────────────────────────────────────────────┐
   │  scene graph + engine (Skia + Taffy + ...) │
   └────────────────────────────────────────────┘
```

What we'd be committing to ship:

- **carbon-react.** A `react-reconciler` host config. About 500-800 lines for a minimal version, around 2000 with full coverage of React's edges (Suspense lanes, hidden subtrees, Offscreen, transitions). React itself comes from npm; we maintain the host config.
- **carbon-vue.** A `createRenderer` adapter. Around 300-500 lines. Vue's reconciler is fully extracted; the surface is tractable.
- **carbon-solid.** Already exists; ~150 lines on Solid's universal renderer. Done.
- **carbon-svelte.** A patched fork of `svelte/internal/client`, replacing ~30 functions to call our scene graph. Around 600-1000 lines plus ongoing maintenance against Svelte's internals (which change between minor versions).
- **carbon-preact.** Either a tiny adapter using Preact's `options.vnode` hooks plus the DOM shim, or a heavier adapter that fully shims `document.createElement`. Around 500 lines on top of the shim.
- **carbon-lit.** Shadow DOM emulation, `<template>` cloning, customElements registry, MutationObserver implementation. The proposal calls it "tier 2" because it's hard. Around 2000 lines.
- **DOM shim.** `Element`, `Node`, `Document`, `Event`, `DOMRect`, `getBoundingClientRect`, plus the three observers. The proposal estimates 1500 lines. Realistic estimate after edge cases shake out: 3000-5000 lines.
- **Layout-flush APIs.** `getBoundingClientRect` returns measured geometry, but the user might call it before layout has run; the shim has to call `core.flushLayout()` synchronously, which means the engine has to expose synchronous layout, which is a non-trivial engine concern. (Today layout is asynchronous from the framework's point of view; making it synchronous on demand has real implications.)
- **Hit-testing for synthetic events.** Each shimmed framework expects pointer events at the DOM level — `addEventListener('click', ...)` on Elements. We need a synthetic event system: hit-test against the scene graph, walk the parent chain, dispatch `click`/`pointerdown`/`keydown`/`focus`/`blur` events that look DOM-shaped. About 1000 lines.
- **Per-framework testing.** Each adapter needs a corpus of representative apps that exercise its surface. React needs Suspense, transitions, error boundaries, refs, portals, hidden subtrees. Vue needs templates, computed, watch, KeepAlive, Teleport. Each adapter's test corpus is a few hundred lines of app code plus assertions.

Total realistic LOC: 8000-12000 lines of new code, plus an ongoing per-minor-version maintenance burden against five frameworks' internals. That's the "5000 LOC" headline number from the proposal expanded to include the long tail.

The triage synthesis archive (`_archive/00-triage-synthesis.md§2.23`) puts the engineering cost at **6-12 person-months**, which lines up with the LOC estimate at typical productivity. To put that in perspective: that's the same person-months budget as the entire `02-binary-size-and-cold-start/` epic. It's the same as the `04-security-and-capabilities/` epic. It's the same as `09-distribution-and-updater/` and `10-devtools-and-testing/` combined. It's a v1.0-blocker-sized commitment.

## The architectural-axis argument

`00-the-frame/what-we-are-not.md§"Not a multi-framework runtime"` has the long form. The short form: if carbon-native commits to running React, Vue, Svelte, Preact, and Lit unmodified, we are committing to *implementing the parts of the DOM specification that those frameworks reach for*. Each of those frameworks was designed for a browser; each one has accreted dependencies on browser-platform APIs that aren't always obvious from the framework's surface but show up in the framework's *third-party ecosystem*.

A user pulls in `react`. So far so good — React itself just calls our reconciler. They pull in `react-router`. Now they need `history`, which uses `window.location` and `window.history`, which we don't have, which means the shim has to fake them. They pull in `framer-motion`. Now they need `requestAnimationFrame` (we have it), `getComputedStyle` (we don't, and faking it is non-trivial), `getBoundingClientRect` (we have it), `MutationObserver` (we have it), and the ability to read computed CSS values from elements (we don't, and faking it requires a CSS engine we don't have). They pull in `@radix-ui/react-popover`. Now they need focus management (we have it), pointer-event semantics (we have most of them), and `getBoundingClientRect` of the trigger element (we have it). They pull in `react-virtual`. Now they need `IntersectionObserver` (we have an implementation), scroll-position introspection (we have it), and the ability to render at 144 Hz on virtualized lists (we hope we do).

Each of those works, partially, until it doesn't. A library that uses one undocumented edge case of `MutationObserver`'s callback ordering breaks. A library that does `el.style.transform = 'matrix(...)'` and then reads back the parsed matrix from `getComputedStyle` — fine for browsers, broken for us — silently produces wrong layouts. A library that depends on `<input type="range">` having browser-default styling produces visible-but-broken UI.

This is exactly what React Native fell into. RN has a JSI bridge to a native rendering layer, which on paper means React works on iOS and Android. In practice, RN spent six years climbing out of "this React library doesn't work on RN" — every time someone wanted to use a popular React library, they discovered it depended on a browser API that RN didn't have. RN's response was the long, painful path of building Native Reanimated, Native Navigation, Native Stack, Native Gesture Handler — replacements for the things the web ecosystem assumed. The replacement components don't share code with their web counterparts. The "write once, run everywhere" promise of RN became "write twice, with different libraries on each platform."

Carbon-native is much smaller than RN. The team is much smaller. The engineering budget is much smaller. We can't afford to be the team that climbs out of "your favorite React library doesn't work" for the next decade. The way we avoid that is not by trying harder to implement the DOM correctly — it's by not promising React works.

## The marketing argument

If we promise React works, the audience that pays attention to carbon-native expects to bring their existing React app over. Their existing React app pulls in 30 npm packages, 25 of which they didn't write and don't fully understand the dependencies of. Five of those 25 reach for some browser API we haven't shimmed. The user opens their app and four of the components are broken in subtle ways.

Their next thought is "carbon-native is broken." Not "the React ecosystem assumes a browser; carbon-native isn't a browser; this is foreseeable." That nuance does not exist for users. Users have an app, the app worked on Electron, the app doesn't work on carbon-native, carbon-native has the bug.

Compare to the alternative pitch: "carbon-native is a Solid-on-tiny-skia desktop framework. Your existing React app does not run; if you want to use carbon-native, you'll write a Solid app or port your React components." The user's expectation is calibrated. If they want a port, they take a port. If they don't, they don't pick carbon-native, which is fine — carbon-native is for the audience that wants the small native app, not for the audience that wants Electron's portability with a smaller binary.

This calibration is what `00-the-frame/what-we-are-not.md§"Not a webview wrapper"` is also about. Once we commit to "your existing X works," every X becomes carbon's problem. Solid-only is a sharper, narrower pitch — and a more honest one.

## The engineering-budget argument

Carbon-native has a small team and a long todo list. The roadmap has 17 epics, most of which are person-months in their own right. Six to twelve person-months on multi-framework support displaces:

- The kernel-extraction work in `02-binary-size-and-cold-start/` (3 months realistic).
- The capability codegen and security story in `04-security-and-capabilities/` (~3 months).
- The build pipeline rebuild in `05-build-pipeline/` (~2 months).
- The distribution/updater work in `09-distribution-and-updater/` (~2 months).
- The devtools work in `10-devtools-and-testing/` (~2 months).

Each of those is a thing carbon-native has uniquely committed to and has marketing-line value. "Smaller than Tauri" is a story. "Capability-checked plugins" is a story. "144 Hz hot-reload" is a story. "Runs your existing React app" is a story too — but it's also the *Tauri* story (Tauri's webview embeds a real browser; your React app already works there, fully). If someone wants their React app to work, Tauri has it solved.

Multi-framework support is not where carbon-native differentiates. It's where carbon-native commodifies. We'd be spending half a year of engineering to be a slightly worse Tauri-shape thing.

## What the proposal got right

It would be intellectually dishonest to dismiss the proposal's argument without naming what it's right about.

**The host-config pattern is real, and it works.** react-reconciler is a robust, stable interface. react-three-fiber, react-pdf, react-nodegui, ink, react-figma all use it in production. If we wanted to ship `carbon-react`, the technical risk is low. The proposal is not advocating for something nobody has built — they're advocating for something five projects have built and that ByteDance ships across hundreds of millions of devices.

**The 80/20 is real for the major frameworks.** React + Vue + Solid + Preact at the basic level (no third-party libraries that touch the DOM) is achievable in a few thousand lines. The proposal's "tier 1" estimate is honest.

**The "Solid plus Char-extension is just one of many possible adapters" framing is internally consistent.** If we shipped multi-framework support, Solid wouldn't be special — it'd be one of five we maintain. The carbon-extensions (lane scheduler, useBox, native signals) would have to be either Solid-only or replicated in each adapter. Which is more work, but not architecturally absurd.

**The proposal's recommendation is "ship Solid first, ship others incrementally."** It's not asking us to ship five adapters in v1. It's asking us to ship Solid in v1 and *commit to the path* of shipping others over time. That's a softer commitment than "ship all five at v1," but the cost is the same — the architectural axis we're committing to is wider.

**Most of carbon-native's plumbing already supports it.** The scene graph is framework-agnostic. The plugin system is framework-agnostic. The build pipeline is mostly framework-agnostic (Babel runs whatever preset you point it at). The renderer doesn't know what's mounting into it. We could ship multi-framework support without rebuilding much; it's mostly additive.

These points are real. They're why the question is open at all. The default is "no" because the costs outweigh the benefits *for what carbon-native is trying to be*, but a different framing of carbon-native — say, "the universal Skia renderer for any reactive framework" — would land on yes.

## What "yes" would commit to

If you want to ship this, here's what it actually means:

1. **Engineering reallocation.** 6-12 person-months over the v1.0 timeline diverted to adapters, DOM shim, observer implementations, hit-testing, synthetic events, layout-flush plumbing, per-framework test corpora.
2. **Marketing reframing.** "Solid-on-Skia" becomes "any-framework-on-Skia." The capability-codegen story is the unique differentiator instead of the framework story; the "small + capability + framework choice" pitch is more complex but more inclusive.
3. **Maintenance commitment.** Each adapter has to track its framework's minor versions. Svelte 5 → Svelte 6 will require adapter rework. Vue 3.x → 4.x ditto. React's release cadence is slow but its internals shift.
4. **Bug-tail ownership.** Every "your favorite React library doesn't work" bug report becomes carbon-native's problem to triage, even if the actual gap is in our DOM shim and the fix is "implement another part of the DOM."
5. **Pivot of `06-dsl/`.** The DSL currently lowers into framework-specific calls (Solid signals, Char-extension primitives). If we support five frameworks, the DSL has to lower into something framework-agnostic — a stable host-call surface that each adapter wraps. That's a real pivot in the DSL design.
6. **Pivot of `10-devtools-and-testing/reactivity-graph.md`.** Devtools that introspect "the reactive graph" need a reactive-graph shape that's common across five frameworks. There isn't one; each framework has different internals. Devtools either becomes per-framework or becomes much shallower.
7. **Pivot of `04-security-and-capabilities/`.** Capability codegen today derives from `@needs` annotations on TypeScript-flavored Solid components. A multi-framework world means capability codegen has to work for any framework's component shape. More general, more brittle.

These pivots cascade. "Add multi-framework support" is not an additive change; it ripples through six other epics.

The honest version of yes: carbon-native becomes "the small Skia-on-Taffy desktop runtime that hosts any web framework." That's a good product. It's a different product than "the Solid-on-Skia desktop framework." It's a Tauri competitor in a way the Solid-only version isn't. We could choose to be that. But it's a commit, not an extension.

## What "no" makes possible

If we hold the line on Solid-only:

- The DSL stays Solid-shaped. `native signal`, `draw`, `on` lower into our specific framework's primitives.
- Capability codegen has one component-shape to walk.
- Devtools have one reactive graph to introspect.
- The DOM shim doesn't exist. ResizeObserver, MutationObserver, IntersectionObserver are not on the roadmap. `getBoundingClientRect` returns nothing because there is no `getBoundingClientRect`.
- The framework epic stays small. The work is the five Char-spec wins (`reactive-primitives.md`, `lane-aware-scheduler.md`, `cross-thread-signals.md`, `style-bind-layer.md`) plus whatever the `solid-vs-char-decision.md` outcome demands.
- We can credibly promise things. "Your scene-graph reactive write happens in this lane, in this frame phase, with this cleanup ordering" is a tighter contract than five frameworks could share.
- Marketing is sharper. "The Solid-on-Skia desktop framework" is an immediate adopt-or-not decision. "The polyglot Skia runtime" is a paragraph of qualifications.

This is the position the project's other epics have been written under. The five load-bearing bets in `00-the-frame/the-five-load-bearing-bets.md` don't include "multi-framework support is the differentiator" — the bets are about size, CPU rendering, QuickJS adequacy, capability ergonomics, and ABI stability. Multi-framework would be a *sixth bet*, and arguably a contradicting one (it widens the architectural axis the other bets narrow).

## Prior-art summary

- **Lynx (ByteDance, 2025).** Shipped multi-framework. Has the engineering budget of a multi-billion-dollar product organization. Ships across hundreds of millions of devices. Worth the cost for them. Different shape than us.
- **Hippy (Tencent).** Shipped React + Vue adapters. Same scale arguments as Lynx.
- **Kraken (Alibaba, archived).** Tried to be a full DOM. Burned years and didn't reach Chromium parity. Rebooted as WebF. Cautionary tale.
- **React Native.** Shipped with one framework (React) that everyone agreed was the framework. Has spent six years climbing out of "your favorite React library doesn't work." Even with a single framework and a 1000-engineer parent company, the climb is hard.
- **NodeGUI / react-nodegui.** Shipped React adapter only. Everyone accepts they write `<View>` not `<div>`. Works fine.
- **react-three-fiber.** Shipped React adapter only. The 3D-targeting community accepts they don't write `<div>`. Works fine.
- **Slint.** No framework adapters; custom DSL. Audience is small and committed.
- **Tauri.** Embeds a real browser. Every framework works because the browser is real. Different model entirely.

The pattern: small teams shipping native frameworks pick one framework. Large teams shipping multi-framework runtimes have multi-billion-dollar parents. We're a small team.

## The question for you

Stripping the noise:

**Do you want carbon-native to be (a) the Solid-on-Skia desktop framework or (b) the polyglot Skia desktop runtime?**

(a) is the default. It commits to a narrower audience but a sharper pitch. The framework epic stays focused. Engineering budget goes to the differentiating parts (capability codegen, kernel size, dev loop). The architectural axis stays single. v1.0 ships in a reasonable timeframe with a coherent story.

(b) is the alternate. It commits to a broader audience but a more diffuse pitch. The framework epic grows to include adapter design, DOM shim, observer implementations, hit-testing for synthetic events, layout flush APIs. Engineering budget redistributes; some other epic slips by 3-6 months. The architectural axis widens to include "any framework that targets a host-config interface." v1.0 either slips or ships with weaker per-area depth.

If you want (b), tell me, and I'll restructure this epic to include the adapter work. I'll rewrite `06-dsl/` to lower into a framework-agnostic host-call surface. I'll rewrite `10-devtools-and-testing/reactivity-graph.md` to be per-framework or much shallower. I'll restructure `04-security-and-capabilities/` to handle multiple component shapes. I'll add `08-framework-layer/dom-shim-design.md`, `08-framework-layer/synthetic-events.md`, `08-framework-layer/observer-implementations.md`, `08-framework-layer/per-framework-adapters.md`, and the per-adapter subfiles for React/Vue/Svelte/Preact/Lit. The framework epic becomes one of the largest in the roadmap.

If you want (a), the rest of this epic stays as written. Solid-only is the explicit promise, documented as such in `what-we-are-not.md`, and we never apologise for it.

## My recommendation if you want one

The default is no. It's the default for the reasons above — engineering budget, architectural axis, marketing calibration, ecosystem-bug-tail ownership, the cascading pivots in five other epics. None of these are absolute; they're a picture of the project that adds up to "be sharp and small, not broad and general."

The path back to yes exists. It's a real choice. If your read of the audience is that "polyglot Skia runtime" is a bigger market than "Solid-on-Skia desktop framework," the math could land the other way. The Lynx folks at ByteDance presumably believed something similar; they were operating at a different scale, but the conviction is similar.

For carbon-native at its current scale, with its current ambitions, with the current set of bets in `00-the-frame/`, no is the cheaper, sharper, more credible answer. Solid-only is the explicit promise.

## Open sub-questions

1. **If we do (a), is the door open later?** Yes — multi-framework support is additive in principle; v1.0 doesn't ship it but v2.0 could. The pivots in other epics are reversible. The marketing pivot is the hardest to walk back ("we said Solid-only, now we support five frameworks") but not impossible.
2. **If we do (a), do we ship a "carbon-react" example anyway as a demonstration?** Probably not; the demonstration creates expectation. Better to write a docs page that points at react-three-fiber and explains the architecture for curious readers.
3. **If we do (b), which adapter ships first?** React, because it's the largest audience and react-reconciler is the most stable surface.
4. **If we do (b), what's our position on Solid?** Solid-with-Char-extensions is one of the five adapters; it's no longer special. We probably stop shipping carbon-extensions specific to Solid; they become a Solid-adapter optional package.
5. **If we do (b), what's our position on the DSL?** The DSL was designed assuming a specific framework target. Lowering into a framework-agnostic host-call surface is a bigger redesign than it sounds.

These are wait-on-the-decision sub-questions; they don't get answered until you pick (a) or (b).
