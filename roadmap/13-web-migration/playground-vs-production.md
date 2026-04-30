# Playground vs production embedding

This is a feature brief, not a decision file. Its purpose is to establish that "the web target" is not one product but two, and that the constraints of those two products differ enough that conflating them — which `production/long-roadmap/03-v3.md` does, and which `production/v2/09-web-target.md` half-does — leads to predictable wrong answers about scope, perf, and maintenance.

The two products are:

1. **The docs playground.** The interactive code-editing surface inside `carbon-native.dev` (or wherever the docs site lives), where readers edit a snippet and see it run.
2. **Production embedding.** A third-party developer building a carbon-native widget for their own site, or for a client's site, or for an enterprise intranet.

Both compile through the same pipeline (`carbon build --target web`). Both produce a WASM bundle plus a JS shim. Both render through the same renderer. *Below the surface*, they look identical. *Above the surface* — the constraints, the audience, the failure modes, the maintenance commitment — they look very different. This file argues for treating them as two products that share infrastructure, not one product with two use cases.

## What the docs playground actually has to do

The use case is concrete. A reader of the carbon-native documentation lands on a page about `<List>`. There's a code block. Below the code block is a rendered preview of the list, with three example rows. The reader edits the code — adds a fourth row, changes the styling, hits "format" — and the preview updates within a few hundred milliseconds. The reader reads, edits, learns, moves on. They were on the page for forty seconds.

That's the workload. It's narrow. It has specific properties:

- **The rendered surface is small.** A list with 5 rows; a button; a layout demo with two panels. Almost never more than a viewport of pixels. Easily inside even tiny-skia-in-WASM's perf envelope.
- **The user is forgiving of cold-load latency.** They came to learn; they expected to wait. A 2-second cold load (downloading the WASM bundle, instantiating the engine, compiling the example, rendering the first frame) is acceptable. A 5-second cold load is borderline. A 10-second cold load loses the reader.
- **Subsequent edits are warm.** The first paint is the slow one; from there, every edit is just "re-evaluate this snippet, repaint." The engine stays loaded. Edit-to-paint latency targets are 100–300 ms — nothing the engine can't hit.
- **The audience is technical.** Developers reading framework docs are willing to tolerate "this only works in modern Chrome / Firefox / Safari." They probably don't try mobile Safari first. They have devtools open; they know how to read errors.
- **The team controls every input.** Examples are written by the carbon-native team. Edge cases are curated. If a particular example breaks the playground, the example gets edited, not the playground. The team defines the workload and the workload conforms to the team.
- **The accessibility story is bounded.** A docs site is itself accessibility-bound (the surrounding prose has to be readable, navigable). The interactive examples within it are demonstrations, not the primary content. A "this canvas-rendered preview is inaccessible to screen readers; here is the full source as a fallback" disclaimer is acceptable.
- **The SEO story is the *page's*, not the playground's.** The page itself has prose, headers, code blocks. The interactive preview is a supplement. Search engines index the page perfectly fine without indexing the canvas.
- **Crashes are recoverable.** If the playground hangs, the user reloads. They might note it as an annoyance but they don't lose money. Compare to a production app where a hang means a furious customer.
- **The maintenance burden is internal.** The team running carbon-native runs the playground. When CanvasKit ships an advisory, the team patches the build at their own pace. No external developer is on the hook.

This use case is genuinely narrow, and the framework can deliver it well. The question is whether to deliver it at all (the value-of-having-a-playground question, addressed in `scope-question.md`).

## What production embedding actually has to do

Now consider the other product. A developer at a financial services company is building an interactive dashboard. They want to embed it inside articles published on their consumer website. The dashboard renders a chart with 50,000 data points, supports zoom and pan, shows tooltips on hover, has accessible labels readable by screen readers, loads on a 3G connection in under 5 seconds, works in Safari 16 and Edge, and is consumed by readers who do not know or care that this is a "carbon-native" anything — they just want to read the article and look at the chart.

That workload differs in every dimension from the playground:

- **The rendered surface can be arbitrary.** Charts with 50,000 points. Dashboards with 100 visible widgets. Tables that scroll forever. The playground's "always small" assumption does not hold.
- **The user is extremely unforgiving of cold-load latency.** Median page-load tolerance for content sites is around 3 seconds; over 5 seconds, the bounce rate climbs steeply. Mobile users on flaky networks are even less patient. A web embed that's slow to load is an embed that doesn't get embedded.
- **The audience is general.** Anyone with a browser. Mobile Safari, desktop Edge, Chrome on a 2017 Android tablet, a screen reader, a keyboard-only user, a regulator who tested it for accessibility compliance. The framework cannot define the workload; the workload is whatever the wider web is.
- **The team does not control the inputs.** A third-party developer who built the embed wrote the code. They might use combinations of features the carbon-native team never tested. They might hit edge cases. They might run on hardware the team never benchmarked.
- **The accessibility story is mandatory.** Public-facing embeds in jurisdictions with WCAG-equivalent regulations (the EU's accessibility act, Section 508, the ADA's evolving web jurisprudence) face real legal exposure if they are not accessible. "This canvas is inaccessible" is not a disclaimer that makes the legal problem go away. The framework has to ship accessibility, properly, and the team has to back it.
- **The SEO story might be the embed's own.** A dashboard embedded in an article is often the focus of the article. If search engines cannot index the data values inside the chart, the article's discoverability suffers. The framework either has to provide an SSR / pre-rendered DOM-mirror story, or accept that production embed users will route around it with their own server-side rendering.
- **Crashes are catastrophic.** A hang in a financial dashboard during market hours is a refund-conversation. A hang in a partner-portal widget is a contract-discussion. The framework's reliability target is much higher than the playground's.
- **The maintenance burden is external.** Third-party developers running carbon-native embeds in production are dependent on the framework working forever, with documented deprecation policies, with security advisories that are honoured promptly, with browser-support matrices that are kept current. The team is on the hook to people they have never met.

These two workloads ask different things of the framework. Some of those things are technically the same (both want low cold-load, both want smooth rendering) but the *level* expected is dramatically different. The playground is fine at "1.5–2 seconds cold, 60Hz on small surfaces, accessibility-disclaimed." Production embed needs "under 1 second cold, 60Hz on arbitrary surfaces, full accessibility, full SEO."

## Why conflating them is dangerous

If the team says "we're shipping a web target," and means production embed, but the architecture and resourcing fit the playground use case, then:

- The bundle size is set for "internal docs site, fast network, modern browser" but production users hit it on 3G mobile, and the embed feels broken.
- The accessibility story is "we'll get to it later" because the playground doesn't need it, but production users hit it on day one and the framework fails compliance audits.
- The browser-support matrix is "Chrome and Firefox latest" because that's what the docs site supports, but production users have Safari 14 visitors and the framework breaks on them.
- The perf is benchmarked on small playground-shape scenes, but production users throw 50,000-point charts at it, and the framework hits its real ceiling visibly.
- The team commits to maintenance "as long as the docs site needs it," but production users expect "as long as carbon-native exists," and the team is suddenly on the hook for a permanent product line they didn't budget for.

If the team says "we're shipping a web target," and means playground, but markets it as production-capable, the mismatch flows the other direction:

- Sophisticated users try to ship production embeds, hit the limits, blame the framework, write the angry blog post.
- The team scrambles to address production-embed concerns reactively, distorting the roadmap.
- The "carbon-native is desktop-only" message is muddled; partners and adopters lose track of what the product is.

The trap here is not unique to carbon-native; it's the default failure mode of any framework that ships a "web target" without explicit scoping. Flutter Web fell into it: built for "Flutter app developers want to share a link to a colleague," ended up marketed as a general web framework, never quite worked for either narrowly enough.

## The product distinction in practice

The team's call on `scope-question.md` either picks Position B (playground only) or Position C (production embed). Treating these as different products even when they share infrastructure means:

### If Position B (playground)

- The build target lives at `carbon build --target web` but is documented as **internal-tier** ("used by the carbon-native docs site; not yet supported for general production use"). It can be on the public CLI but with an `--experimental` flag and a doc note.
- The bundle size envelope is **2–3 MB gzipped is fine.** The docs site can preload, cache aggressively, and the audience tolerates the latency.
- **Browser support is the docs site's** — modern Chrome, modern Firefox, modern Safari. Mobile-Safari support is best-effort.
- **Accessibility is best-effort with a disclaimer.** The playground does not claim WCAG compliance. The surrounding docs prose is fully accessible; the interactive previews are demonstrations.
- **No SEO commitment.** Search engines index the surrounding prose; the interactive surface is invisible to them. Acceptable.
- **Maintenance is "as long as the docs site needs it."** If carbon-native pivots away from the playground in v4, the web target sunsets too, with deprecation telegraphed but no public-product back-compat to honour.
- **No public deprecation policy.** Internal-tier means we can break it between releases.
- **Perf benchmarks are scene-shaped to the playground.** Small surfaces, simple animations, edit-to-repaint within 300 ms.
- **The capability story is "stripped at build."** The playground doesn't run plugins; the build pipeline rejects unguarded native fn calls; users never see the capability machinery on the web side.
- **Crash UX is "show a friendly error, suggest reload."** The playground recovers; the user retries; everyone moves on.

This is a tractable, well-scoped product. Multi-quarter to ship initially, low-tens-of-percent of an FTE to maintain. The trade-offs are honest.

### If Position C (production embed)

The same build target, but with dramatically expanded surface area:

- The build target is **publicly supported.** `carbon build --target web` is a first-class verb, with documentation, versioning, semver guarantees, and a deprecation policy.
- The bundle size envelope tightens to **under 2 MB gzipped, ideally under 1 MB for "embed widget" use cases.** This forces choices in the renderer (tiny-skia over canvaskit) and may force the JS engine to use V8-in-the-host-browser rather than QuickJS-in-WASM.
- **Browser support is the wider web's** — Safari 14+, Chrome last 2 versions, Firefox last 2, Edge last 2, mobile Safari, mobile Chrome. The test matrix is multiplied; CI cost is multiplied.
- **Accessibility is mandatory.** WCAG 2.1 AA at minimum. AccessKit-to-DOM-mirror has to ship. Real screen-reader testing has to happen. Real legal review of the accessibility statement has to happen.
- **SEO has to be addressed.** Either an SSR pre-render path (the engine renders to HTML at build time, ships the markup as a fallback, hydrates to canvas on load), or an explicit "this is for non-SEO surfaces only" caveat that limits the addressable market.
- **Maintenance is permanent.** Once shipped, deprecation is a multi-year process; back-compat is honoured; security advisories are addressed in days, not weeks.
- **Public deprecation policy.** Two-major-version notice for breaking changes; explicit version-skew guarantees.
- **Perf benchmarks are scene-shaped to production.** Large tables, complex animations, real-world data densities. CI gates regressions. The benchmarks themselves are work.
- **The capability story has to be coherent.** Either honest stripping with documented build reports, or a parallel web-permission system mapped to browser APIs, or a hybrid. None is free; one has to be designed.
- **Crash UX is the framework's reliability story.** Crashes are bug reports, not "reload and try again."

This is a major product line in its own right. Multi-FTE-year commitment for the initial build; ongoing FTE-equivalent for maintenance. The trade-offs are the topic of `scope-question.md`'s Position C debate.

## What gets shared between the two

Even though playground and production are different products, they share enough infrastructure that building one is meaningfully cheaper if the other is also built (or planned). The shared pieces:

- **The build pipeline.** `carbon build --target web` is one tool that produces both. The output differs only in build-flags (capability-strip mode, asset-handling, optimisation levels).
- **The renderer.** Whichever rasterizer we pick (tiny-skia or canvaskit), one renderer serves both surfaces.
- **The JS engine.** QuickJS-in-WASM (or V8 host, if we go that way) is one decision serving both.
- **The plugin manifest's `web_behaviour` field.** Same field, same semantics, same enforcement; both surfaces use it identically.
- **The renderer abstraction discipline in v1.** Same architectural cleanness benefits both.

The pieces that differ are mostly *non-engineering*: docs, browser-support matrix, accessibility commitments, deprecation policy, maintenance funding model. These are real, but they are not the engineering work — they are the product-management overhead.

This is why Position B-with-an-eye-on-C is sensible if you're inclined to ship at all: the engineering serves both, and most of the maintenance/commitment cost lives in the product-management half. Build B; if specific paying customers later ask for C, the engineering lift to expand is much smaller than starting from scratch.

## Where the source material conflates them

`production/long-roadmap/03-v3.md` proposes the web target as a v3.0 deliverable with these properties:

- "Web devtools bridge — Carbon devtools attach to the web build the same way they attach to desktop. Goal: one debugger, two targets."
- "Web stdlib variants — stdlib components fall back to platform behaviors where appropriate (e.g. focus rings, scroll inertia). Goal: web feels native."
- "Server-side render of first paint — initial canvas state pre-rendered to image for fast hero. Goal: no white flash."
- "Performance parity within 2× of desktop for typical UI."

These are production-embed-shaped features (devtools attach implies third-party developers debugging their own apps; SSR implies SEO-sensitive pages; perf parity implies competing with native web). The doc presents them as if they were the same effort as the docs-playground use case. They are not.

`production/v2/09-web-target.md` is more honest, scoping the target to "embeds, the docs playground, and 'try this snippet' UX" — this is closer to Position B. But even there, the "marketing and documentation can embed live components" line elides the difference: marketing demos *on the carbon-native homepage* are playground-scale; marketing demos *on a customer's homepage* are production-embed-scale.

`production/ecosystem/09-docs-playground-scaffolding.md` is the cleanest source-material framing: explicitly identifies the playground as the use case, explicitly says "the plugin layer doesn't work in the playground (no native code) — but that's *fine*," explicitly notes "Don't promise feature parity." This is Position B framing, and it is the framing that the rest of this folder follows.

## What this file recommends

(Recommends, doesn't decide. The decision lives in `scope-question.md`.)

If carbon-native ships any web target:

1. **Pick a target audience explicitly** — playground or production. Do not ship "both" without explicit scoping for each.
2. **Mark the surface tier in the docs.** "Internal / experimental" if Position B; "supported / GA" if Position C. Users should never have to guess.
3. **Match the perf benchmarks, browser-support matrix, accessibility commitment, and maintenance policy to the chosen tier.** Do not benchmark to playground scale and ship to production users; do not commit to production-grade accessibility on a playground budget.
4. **Make the difference between targets visible at the CLI.** A single `--target web` flag that produces different artifacts based on a `--mode internal` vs `--mode production` switch is one workable shape; another is two separate verbs (`--target web-playground` vs `--target web-embed`). Either way, the build's audience should be selectable, not ambient.

The biggest risk to the web target is not the engineering. The engineering is hard but tractable. The biggest risk is shipping Product A while marketing Product B. That mismatch has killed every framework that has fallen for it; carbon-native should not.

## Open sub-questions

These are downstream of `scope-question.md`. None of them gate the call.

1. **If we ship Position B, is the playground source code in this repo or in the docs site repo?** Solid puts it in the framework repo (good for release coupling); Astro puts it in the docs repo (good for docs-site agility). Either is workable. Conventions matter for contributor expectations.
2. **If we ship Position B, can third parties self-host the playground?** I.e., is the build tooling installable for someone who wants their own carbon-native playground on their own docs site? "No" is simpler; "yes" is closer to Position C in disguise.
3. **If we ship Position C, what's the embed-API shape?** Is the embed `<script type="module" src="...">` plus a Web Component? Plus an iframe? Plus a JS API that mounts into a `<div>`? Each shape has different security, perf, and integration trade-offs.
4. **If we ship either, how do we surface "this feature is desktop-only" in the editor?** When a developer writes `native fn` in their app and previews it on web, the IDE should warn at write-time, not surprise them at build-time. This crosses into `10-devtools-and-testing/` and `01-cli/error-ux.md`.
5. **What's the analytics commitment on the playground / embed?** Does the playground phone home with edit telemetry (helpful for understanding what users try to do, harmful for trust)? The default per the wider roadmap is no telemetry without consent; the playground might justify a narrow opt-in for "share this snippet" features. Worth thinking about before shipping.
6. **If Position B is "internal-tier", does the build pipeline ship with carbon-native at all, or only inside the docs-site repo's tooling?** Hiding it entirely defends the boundary; making it available makes the boundary porous. There's no clean answer.
