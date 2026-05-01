# 13 — Web migration

This epic exists to answer one question: do we ever ship a web target for carbon-native, and if so, in what shape and at what time? It is a **decision initiative**, not a build initiative. There is no roadmap of work to do here unless the decision in `scope-question.md` lands on something other than "skip." If that decision lands on "skip," this whole folder is a record of the rejected option and the reasons we rejected it. If it lands on "playground-only" or "embed," this folder turns into the planning surface for that work — but only after the call is made.

The frame to start from is `00-the-frame/what-we-are-not.md`: carbon-native is desktop-first, with mobile and web flagged explicitly as pending decisions rather than commitments. The default position is desktop-only. Everything in this folder is the "what would we do if we changed our mind" exercise, written so that changing our mind would be cheap and well-scoped rather than panicked and over-broad.

## What a web target would even be

When the source material in `carbon-ideas/` proposes a "web target," it does not mean what most people assume. It does not mean "carbon-native apps run in a browser tab as fully-featured applications." It does not mean "you can deploy your desktop app to the web with one command." It does not mean "a Tauri-shaped JS-and-CSS rewrite." It means something much narrower: **the same Solid + JSX + tiny-skia rendering pipeline, cross-compiled to WebAssembly, painting into a `<canvas>` element, with no plugins, no filesystem, no windows, no native APIs, and no expectations of feature parity with the desktop runtime.**

In other words: the web target is a render-only WASM thing that can host the visual output of a carbon-native app, but cannot host an actual carbon-native app. The DSL compiles. The components mount. The reactive graph runs. Drawing happens. Anything that needs the OS — clipboard, filesystem, networking beyond `fetch`, system tray, notifications, OAuth via system browser, signed updaters, multi-window — simply does not exist. A `native fn` declaration either compiles to a stub that throws at runtime or fails to compile at build time, depending on a build flag. A `@needs(fs.read)` annotation either degrades gracefully or rejects the build outright. The web is a surface where the framework's *front end* is alive but its *back half* is missing.

This is a specific shape, and it has specific use cases:

- **A docs playground.** The carbon-native documentation site has live, editable code examples — the "edit this snippet, see the result" pattern that Solid, Vue, Svelte, Astro, and every credible framework documentation site has popularised. Running those examples means running the framework. Running the framework in the browser means a web target. The playground does not need plugins; it needs to draw a button, mount a list, animate a transition, prove the reactivity works. The render-only surface is sufficient.
- **Embedded marketing demos.** A blog post titled "How carbon-native renders 100k rows" wants to embed an actual scrolling table the reader can interact with, not a screenshot of one. Same surface as the playground, different host page.
- **An "embed anywhere" story for production.** A financial dashboard inside a news article. A widget on a partner site. A piece of an internal corporate intranet that wants the carbon-native rendering quality without the desktop installation footprint. This is the most ambitious use case, and the one where the trade-offs are sharpest, because production embed is "real users, real network conditions, real expectations" — categorically different from a docs page that the team has full control over.

These three use cases share infrastructure but have meaningfully different constraints, which is why `playground-vs-production.md` is a separate file. Lumping them together is how you end up promising things you cannot deliver.

## What a web target is *not*

Listing the things this is not, because the term "web target" is overloaded and most readers will mentally substitute one of the wrong meanings:

- **It is not Flutter Web.** Flutter Web is the cautionary tale; the rest of this epic argues against repeating its mistakes. Flutter Web ships the entire Flutter rendering engine (CanvasKit) plus the Dart-to-JS or Dart-to-WASM compiled app, plus a layer that tries to bridge mobile-shape gestures and lifecycle to a browser shape. The result is a 6+ MB initial download for "hello world," visible jank on scroll, broken accessibility because every text node is a custom-painted glyph the screen reader cannot see, and SEO that does not work because there is no DOM. Flutter Web exists, technically. Almost no one ships production apps on it. The teams that did mostly migrated back to Flutter mobile + a separate React/Next web app.
- **It is not a "carbon-native runtime that happens to run in a tab."** The carbon-native runtime, as designed for desktop, is a Rust binary that links tiny-skia, fontdue, taffy, tao, and rquickjs. Most of those compile to WASM, but `tao` doesn't (no OS windows in a browser), the plugin loader doesn't (no `dlopen` in WASM), and the entire native plugin ABI doesn't (no `.dll`/`.so`/`.dylib` to load). What ships to the web is a *subset* of the runtime, with the OS-touching half removed. Calling it "the runtime" misleads.
- **It is not a path to "build once, ship everywhere."** That promise has killed every framework that has made it. React Native promised it, walked it back to "learn once, write everywhere," and is still arguing about whether even that survives. Flutter promised parity-on-mobile-and-web, and shipped two products that look the same and behave subtly differently. Carbon-native does not make this promise. The web target, if it ships, is a *deliberately reduced* surface, marketed as such. "The same components, in the browser, for read-only display" is the honest pitch. Anything more is fiction.
- **It is not a path to escape from desktop.** If carbon-native's desktop story is failing, a web target does not save it; it dilutes attention away from the thing that matters. The web target only makes sense as a complement to a working desktop product, not a substitute for one.

## Why this epic exists at all

If web is so reduced and so risky, why is the question on the table? Three reasons.

First, **the docs playground use case is real and load-bearing**. Frameworks without playgrounds get adopted at a fraction of the rate of frameworks with playgrounds. Solid's adoption inflected when its playground landed. Astro's, Svelte's, Vue's, every modern docs site has interactive examples. If carbon-native's docs site has only static screenshots and downloadable starter projects, the conversion rate from "saw the homepage" to "ran `carbon create`" is significantly worse. A playground requires running the framework in the browser. Running the framework in the browser requires a web target. There is no around-it.

Second, **the embed-anywhere story is genuinely interesting at the margin**. Not as a primary product surface — that would dilute the desktop pitch — but as a thing some teams genuinely want and would pay for. A company that builds a carbon-native financial dashboard for desktop and also wants an embeddable read-only version for client websites is not a hypothetical use case. Whether carbon-native is the right framework to address that market is exactly what `scope-question.md` exists to argue about.

Third, **even if we never ship it, the architectural question of "could we ship it" exerts gravity on v1 decisions today.** Keeping the renderer abstraction clean enough that tiny-skia could be swapped for a WASM-compiled equivalent is a discipline worth maintaining whether or not we exercise it. Keeping the plugin boundary explicit means that "all plugin calls fail on web" is a one-line behaviour rather than a multi-month porting nightmare. The "keep doors open" cost is low if you know what doors you might want to walk through. So: even committing to "skip" benefits from having thought through what we'd be skipping.

## What this epic does not cover

- **Mobile.** The mobile version of this question lives in `12-mobile-migration/`. The two are deliberately separate decisions, with deliberately separate timing. Web is the lower-risk new platform — no app store review, no native compositor, no MDM, no per-OS signing — which is why the source material in `production/long-roadmap/03-v3.md` proposes web before mobile in the v3.0 / v3.1 ordering. We do not import that ordering as a commitment, but we do note that if both happen, web is the cheaper one to do first.
- **Webview embedding.** The "should carbon-native ship a webview-island escape hatch on desktop" question is not this question. That one is rejected by the guardrail in `00-the-frame/what-we-are-not.md` ("not a webview wrapper, even partially") and revisited only if a paying customer demands embedded Stripe Checkout. The web target proposed here is the *opposite* direction — carbon-native running inside a browser, not a browser running inside carbon-native.
- **Server-side rendering of carbon-native apps for SEO.** Some source material proposes that the engine could pre-render a scene graph at build time and ship the markup as an SEO fallback. This would be a feature *of* the web target if the web target ships; it is not a separate target. It is mentioned in `if-we-ship-it.md` and not given its own file.
- **Distribution and updates.** Web apps are updated by reloading the page. There is no installer, no signed binary, no updater, no rollback channel — and therefore none of the work in `09-distribution-and-updater/` applies. This is a feature, not a bug; the web target's escape from that complexity is part of what makes it cheaper.
- **The capability system.** Capabilities on web are a completely different beast — the browser has its own permission model (Permissions API, secure contexts, user activation gates, third-party cookie state) that does not map onto carbon-native's `@needs` system cleanly. The most honest thing the web build can do is *strip* most capabilities at build time and *fail noisily* on the rest. The detail lives in `if-we-ship-it.md`.

## Files in this epic

- **`scope-question.md`** — **CHOICE.** The load-bearing decision in this epic. Three positions: skip entirely, ship for playground-only, ship for production embedding. This file lays out what each buys, what each costs, and what comparable projects have done. It does not pre-decide.
- **`canvaskit-tradeoffs.md`** — Feature brief. The technical reality of Skia-in-WASM as a rendering surface. Size envelope, performance ceiling, where the "performance parity within 2× of desktop" claim from the source material breaks down. Why we'd cap the Table primitive's row count differently on web than on desktop.
- **`playground-vs-production.md`** — Feature brief. The two main use cases have very different constraints (latency, scale, plugin support, error UX, accessibility expectations). Treating them as one product is a mistake; treating them as two products that share a build target is the honest framing.
- **`if-we-ship-it.md`** — Feature brief. The architectural shape the web target would take if the call in `scope-question.md` lands on B or C. Where tiny-skia compiles to. How QuickJS gets into WASM. How capability gating works. What the binary budget looks like and how it cross-references `02-binary-size-and-cold-start/`.

## Reading order

If you have never thought about this epic before, read the four files in this order:

1. `canvaskit-tradeoffs.md` — to understand what's technically on the table.
2. `playground-vs-production.md` — to understand that "the web target" is two products, not one.
3. `if-we-ship-it.md` — to see the architectural shape if we did ship.
4. `scope-question.md` — to make the call.

If you only have time for one file, read `scope-question.md` last; the other three exist to make that decision well-informed.

## Status snapshot

- No web target exists today. No prototype. No CanvasKit integration. No WASM build target in the CLI.
- The renderer abstraction in v1 happens to keep tiny-skia behind an interface that *could* be swapped for a WASM-compiled equivalent. This is the "keep doors open" property and is worth preserving regardless of whether we ever ship.
- The default v1 position, per `00-the-frame/what-we-are-not.md`, is that carbon-native is desktop-only. Web is open-question, not commitment.
- The docs site is currently planned in Astro + MDX (`carbon-ideas/production/ecosystem/09-docs-playground-scaffolding.md`). Whether the playground inside that site uses a real web build or mocks the engine is the most immediate practical version of this question.

## Decision dependencies

The call in `scope-question.md` interacts with several other epics:

- **`07-renderer/`** — if web ships, the renderer abstraction needs to stay clean. Today it mostly is, but several places assume a `softbuffer`-shaped pixel surface; making those abstract enough to host a WASM `<canvas>` backend is small work *now* and large work later.
- **`02-binary-size-and-cold-start/`** — the WASM binary has its own size budget, which is *worse* than the desktop binary's because it has to download over the network on cold visit. The 1.5 MB desktop number does not transfer; web is a different game with its own envelope. `if-we-ship-it.md` makes this explicit.
- **`03-plugin-system/`** — every plugin needs to declare its `web` behaviour: stub, throw, fall-back-to-shim, or simply unavailable. This is a manifest field that costs nothing to add today and saves a renaming pass later.
- **`15-documentation-and-onboarding/`** — the playground is part of the docs experience, and "no playground" or "fake playground" or "real playground" is a docs-site decision as much as a web-target one.

## Open sub-questions

These are pending the call on `scope-question.md`. None of them is worth answering before that call is made.

1. **If we ship for playground only, can the playground be hosted?** I.e., is the web build a thing carbon-native users can deploy themselves, or is it a thing only the carbon-native docs site uses, with the build tooling marked internal? "Internal-only" is meaningfully smaller scope and less commitment.
2. **What's the lifetime promise?** A web target that ships and is then unmaintained becomes a liability — security advisories on CanvasKit, browser API drift, and the docs playground rotting away. If we ship, we're committing to the maintenance forever, or to a clear deprecation policy with telegraphed sunset dates.
3. **Where does the web build live in the CLI verb hierarchy?** `carbon build --target web`? `carbon build-web`? A separate CLI? `01-cli/command-surface.md` will need to be updated whichever way this goes.
4. **What does the lockfile look like for web builds?** Capabilities still need to be declared; some are no-ops on web, some are errors on web, some are degraded behaviours. The lockfile shape from `04-security-and-capabilities/` doesn't naturally extend to "this capability is not honoured on this target." Worth thinking about before adding a target.
5. **Does the web target run the same JS bytecode as desktop?** The desktop pipeline ships QuickJS bytecode (`.qbc.zst`). On web, QuickJS-in-WASM can theoretically eat the same bytecode, but the trade-offs differ — at small scales, shipping pre-compiled bytecode plus QuickJS-WASM may be larger than shipping minified source plus the browser's V8. This is a `if-we-ship-it.md` consideration.
