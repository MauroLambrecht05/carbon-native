# Choice: does carbon-native ship a visual editor, and at what shape?

This is the load-bearing decision in the AI-and-tooling epic, and it's the one most likely to consume the team if it's answered without care. The proposal in `carbon-ideas/production/long-roadmap/04-v4.md` is the maximalist version: a visual editor with bidirectional source sync, drag-to-edit canvas, component library panel, layout-constraint inspector, AST-patch pipeline that AI codegen also writes through, multi-cursor CRDT collaboration, threaded comments on nodes, design branches with three-way AST merge, Figma and Sketch round-trip, and design-token import/export. That document estimates "v4" — the *fourth* major release — as the version where this lands.

The instinct it captures is real. A visual editor is the thing people who built Figma and Webflow and Framer and v0 will tell you their framework was missing. It's also the thing every framework team has been told they should ship for thirty years, and the thing that has destroyed enough framework teams to be its own genre of failure.

This file lays out three positions. **It does not pre-decide.** When you've picked, tell me which option, and I'll write the consequences across this epic and into `10-devtools-and-testing/` (where any inspector lives architecturally) and `06-dsl/` (where DSL canonicalization, if we did it, would live).

## What "visual editor" actually means

Before evaluating options, get clear on the spectrum. "Visual editor" is not one thing. It's a set of capabilities, each of which can be present or absent:

1. **A pane that shows the running app's component tree.** Like React DevTools or Solid DevTools — but pointed at carbon-native's scene graph instead of the DOM. Read-only. The developer browses the tree, sees what's mounted where.
2. **A pane that shows the props of the selected component, with editable fields.** Click a `<Button>`, see its `label="Save"` and `disabled={false}` props, edit `label` to `"Submit"`, see the running app update. State changes are scoped to the running session — they don't write back to source.
3. **A pane that shows the props of the selected component, edits write back to source.** Same as 2, but the edit produces a Babel AST patch that's written to the `.tsx` file on disk. The developer's editor sees the file change and re-renders. This is the bidirectional-sync line — once you cross it, the editor and the source file are equivalent representations.
4. **A canvas where the developer drags components onto a frame, drag-to-position, drag-to-resize, drag-to-reparent.** The Webflow / Framer / v0 model. Source code is generated; the canvas is the primary surface; the source is the artifact.
5. **A canvas with constraint-aware layout** — drags produce flex/grid declarations rather than absolute coordinates. Edits remain responsive when the window is resized.
6. **CRDT-backed collaboration** — multiple humans on different machines edit the same canvas at once, see each other's cursors, comment on nodes, branch and merge designs.
7. **Round-trip with Figma and Sketch** — design tokens flow in, components flow in, edits in either direction surface as diffs in the other.
8. **AI codegen integration** — natural-language prompts produce AST patches written through the same pipeline as visual edits. The visual editor is the surface on which AI changes appear.

Capability 1 is in scope by default — it's part of `10-devtools-and-testing/`'s scene-graph inspector and not really "visual editing." Capability 8 is in scope by *exclusion* — `rejected-ai-features.md` rejects first-party AI codegen. Capabilities 2 through 7 are the question.

The three positions below correspond to three places along the 2-through-7 spectrum.

## Position A: never. Third-party scope.

Carbon-native ships no visual editor at any tier. The framework provides a stable DSL, machine-readable manifests, comprehensive types, and a documented inspector wire protocol. Anyone who wants a visual editor — third-party VS Code extension, JetBrains plugin, Figma plugin, Cursor integration, hobbyist OSS project — builds one against those substrates. The framework team's job is to keep the substrate stable enough that third parties can rely on it.

**What this buys.**
- Zero ongoing maintenance cost for the framework team. A visual editor is a multi-year product with its own UX, accessibility, internationalization, performance, and feature-request firehose. Not having one means none of that lands on the framework team.
- Strategic clarity. The framework's pitch is "tiny native runtime + capability codegen + Solid + tiny-skia." A visual editor isn't anywhere in that sentence. Saying "no" makes the pitch easier to remember and easier to evaluate.
- Ecosystem health. Third parties build visual editors when there's a market for them. If there's no market — if developers are happy editing TSX directly — no third party builds one, and that's a signal the team would have wasted years building it. If there *is* a market, third parties will build something better-fit-for-purpose than a framework team can, because they can specialize on visual editing instead of also doing everything else.
- Optionality preserved. Position A doesn't preclude shipping a visual editor later. It precludes shipping one now and into the foreseeable future.

**What this costs.**
- The carbon-native demo, in keynote form, has no "watch the canvas update as the developer drags a component" moment. That is a real marketing cost. v0 has the moment. Webflow has the moment. The framework has to win on a different axis (size, perf, security) instead.
- Some kinds of developer onboarding are slower without a visual editor. A designer who's never touched JSX has a steeper ramp. A junior developer who's used to dragging components has to learn to type them. Whether this matters depends on whether the framework's audience includes those people, which is a separate decision (see `00-the-frame/what-we-are.md` — the audience is "JS developers who want to build native desktop apps," not "designers" or "no-code makers").
- "But Tauri/Electron/Flutter has X" pressure. Flutter doesn't have a first-party visual editor either, but FlutterFlow does (third-party). Tauri doesn't have one. Electron doesn't have one. So the precedent for "framework with no visual editor" is solid; the pressure is mostly self-imposed.

**Who lives here.** Most successful frameworks. React doesn't have one. Vue doesn't have one. Svelte doesn't have one. Solid doesn't have one. Tauri doesn't have one. Electron doesn't have one. The visual-editor-as-first-party-product pattern is *almost exclusively* a product-company move (v0, Bolt, Replit), not a framework move.

**Effort.** Zero. Already where we are.

## Position B: first-party but limited. JSX-tree inspector with editable props.

The framework ships a small, tightly-scoped inspector that does capabilities 1 and 2 from the list above: it shows the running app's component tree, lets the developer click into a node, and lets them edit props live in the running session. **It does not write back to source.** Edits are session-only — they last until reload, then they're gone. The inspector is bundled with `carbon dev` (or shipped as a small companion app) and is part of the devtools surface.

This is approximately what React DevTools does, plus what Tauri's inspector does, plus what most Electron apps end up with via Chrome DevTools. It's the conservative, well-trodden version of "visual editing."

**What this buys.**
- The "developer can poke at running state without restarting" affordance. Useful for understanding why a component is rendered weirdly, without needing to add console.logs. This is genuinely valuable; React DevTools earned its place in the toolchain.
- A modest answer to the "but doesn't carbon-native have a visual editor?" question. "Yes — there's an inspector with live prop editing. Source-of-truth is the TSX, not the inspector. We don't ship a canvas editor."
- The work fits naturally inside `10-devtools-and-testing/` and reuses the same inspector wire protocol that the scene-graph viewer uses. Marginal cost over what we'd ship anyway.
- It maintains the "TSX is the source of truth" property of the framework. Visual edits are debugging tools, not authoring tools.

**What this costs.**
- The work itself: a UI for browsing the tree, a UI for editing props with proper typed inputs (string, number, boolean, enum, color, etc.), a wire protocol for "poke this prop on this component to this value," a story for "what happens when the developer's edit collides with a re-render."
- Ongoing maintenance: every new component that ships in stdlib needs its prop types reflected in the inspector's editor. If the inspector's editor doesn't keep up with stdlib, there are components whose props can't be edited. Alternative: editor becomes purely type-driven and uses the typed declarations from `codegen-from-manifests.md` as its source of truth. Probably correct, definitely more work.
- Edge cases: how does it handle props that come from signals? From context? From parent components? Editing a derived value isn't meaningful. Editing a context value is meaningful but tricky. The right answers exist; finding them takes time.
- Estimated 6–10 person-weeks for a credible v1, with ongoing 1–2 person-weeks per release for keeping up with stdlib.

**Who lives here.** React (DevTools), Solid (DevTools), Tauri (Inspector). This is the well-trodden path. The framework team can adopt the existing protocol shape (CDP-extended, per `10-devtools-and-testing/cdp-shape-question.md`) and let any tool that speaks CDP attach.

**The bidirectional-sync line is the constraint.** The reason this position is "limited" is specifically that it doesn't cross capability 3 — the line where edits write back to source. Once you cross that line, you have to canonicalize the source format (so visual edits don't churn diffs), you have to handle merge conflicts (when source and visual edits drift), and you have to commit to the round-trip being lossless forever (or break every existing visual edit when you change a Babel transform). Position B sidesteps all of that by saying: visual edits are runtime tweaks. They don't persist. The source is sacred.

**Effort.** Medium. 6–10 person-weeks initial; 1–2 weeks per release ongoing.

## Position C: full visual editor. Bidirectional source sync, CRDT collaboration, Figma round-trip.

This is the `04-v4.md` proposal in full. Capabilities 3 through 7. The framework ships a visual editor (built in carbon-native, naturally — dogfooding) that has a canvas, a component-tree pane, a prop editor, a layout-constraint inspector, drag-to-edit, drag-to-reparent, drag-to-resize. Edits are AST patches written back to TSX through a canonicalized formatter so diffs stay clean. Multiple humans collaborate on the same design via a CRDT. Comments thread on tree positions. Figma and Sketch plugins push design tokens and components in either direction. The editor itself ships on desktop, web, and iPad (per the v4 proposal). The AI codegen pipeline (`rejected-ai-features.md` notwithstanding — under Position C, it would have to be reconsidered) writes through the same AST-patch pipeline.

**What this buys.**
- The "carbon-native is the design substrate, not just the build target" pitch. A designer can author in carbon-native without writing TSX. A non-engineer stakeholder can comment on a flow without learning git. A team can have one source of truth (the design = the source) instead of the perpetual Figma-versus-code drift.
- Genuine product differentiation. No other open-source desktop framework has this. Tauri doesn't. Electron doesn't. Flutter doesn't (FlutterFlow is third-party and proprietary). Carbon-native shipping a first-party visual editor would be a category move.
- A platform for the AI codegen story to land on. AST patches from an LLM use the same pipeline as AST patches from a drag. Suddenly "carbon AI codegen" is a real product, because there's a visual surface for it to render into.
- Strategic ownership of the authoring experience. Third parties can build editors against the substrate, but the canonical one is yours, which means you decide the UX direction, the file format, the interop story.

**What this costs. This is the whole question.**

The estimate in `04-v4.md` is "v4" — the fourth major release. v4 lands after v1, v2, v3. v1 is itself the project we're scoping in this entire roadmap. v2 is mobile and web targets (which we've deferred). v3 is enterprise hardening. So Position C is, by the source material's own admission, an *eight-to-ten-year* commitment. That's longer than most JS frameworks have existed.

Breaking it down:

- **The visual editor itself** is a desktop application of comparable complexity to Figma's desktop client. Figma's desktop client has hundreds of engineers behind it. Even a stripped-down version — canvas, tree, props, layout, drag, undo, file format, plugin API — is 50–100 person-years of work conservatively. The framework team is currently 1–3 people. The math does not work without raising a Series B.
- **DSL canonicalization** has to be load-bearing for bidirectional sync to function. This means: TSX → AST → canonical TSX is idempotent and lossless, including for every JSX construct, every TypeScript construct, every comment, every formatting choice. Prettier exists; it doesn't quite do this; making it do this is its own multi-year project. And every Babel-transform change has to preserve the canonicalization, forever. This is the kind of constraint that makes the DSL impossible to evolve.
- **AST-patch pipeline.** Every visual edit is an AST patch. Patches have to commute (or merge correctly when they don't). This is research-grade computer science when you're serious about it. ProseMirror is the closest existing system; it's been worked on since 2015 and is still finding edge cases.
- **CRDT collaboration** means picking a CRDT (Yjs is the frontrunner; alternatives exist), wiring it through the AST-patch pipeline, building presence/cursors/selection, building branching/merging, building the network protocol, hosting (or specifying hosting for) a sync server. Each of these is a 6–18 month project. The hosting question alone — does the framework team run a sync service, like Liveblocks or Hocuspocus? does it specify a protocol and let third parties host? — is a business-model decision the framework hasn't made.
- **Figma round-trip** depends on Figma's plugin API, which moves. Sketch round-trip depends on Sketch's file format, which is a closed product owned by a company that's been in a slow death spiral since Figma launched. Penpot is open-source and stable but tiny. Each integration is 3–6 person-months for a v1, and ongoing maintenance is "however much Figma decides to break in their next release."
- **Determinism for replay** (a v4.4 deliverable in the source) requires every part of the runtime to be virtualizable: clocks, RNG, timers, scheduler. Every plugin has to opt into determinism. The cost is paid by every app that ships, whether or not they use replay. The benefit is paid out to a thin slice of users (compliance audit, AI training corpus). The benefit-to-cost ratio is bad.

The honest version of Position C is: *carbon-native becomes a different company.* It stops being a framework team and becomes a design-and-collaboration product team. The framework continues to exist as a substrate underneath, but the headline is the editor, and the resourcing follows the headline. This is not a hypothetical — it's exactly what happened to Figma's engineering team after the design tool became the headline product. The web standards work didn't stop, but it stopped being what the company was about.

**What this buys, to be fair.** If it works — if the team actually ships a credible visual editor with bidirectional sync — carbon-native is in a category of one. There is no other open-source desktop framework with this capability. The market position would be enormous. The argument for taking the bet is real.

**What comparable projects have done.**
- **Figma** built the visual-editor-with-real-time-collaboration. They are a $20B company. They did not also build a framework.
- **Webflow** built the visual-editor-with-source-export. They are a $4B company. They did not also build a framework.
- **v0** (Vercel) built the AI-codegen-with-visual-editor. They have shipped it as a product layered on top of React + Tailwind + Next.js. They did not also build a framework.
- **Framer** is the closest to "framework + visual editor" in one product. They've been building it since 2014. The combination has cost them market share — Framer is now primarily an editor that exports React, not a framework that has an editor.
- **FlutterFlow** is "Flutter + visual editor." Third-party. Profitable. Decoupled from the Flutter team.
- **Lovable, Bolt, StackBlitz**: AI-codegen-first; visual editor is a layer.
- **DhiWise, AppGyver, Bubble, Glide, Adalo**: visual-editor-first, no real framework.

The pattern across the field: visual editors and frameworks are different products built by different teams with different funding models. When a framework team has tried to ship both, they have either failed at the editor (Polymer Designer) or pivoted away from the framework (Framer).

**Effort.** Multi-year. Conservatively 50+ person-years. Not achievable with current team size. Plausibly achievable with significant outside investment, on a horizon where the desktop framework would no longer be the company's primary product.

## What the question really is

Stripping the noise, the question is: **how much of the team's identity is "framework" versus "authoring product"?**

If the answer is "we are a framework, full stop": Position A. Don't ship any visual editor. Let third parties build them against a stable substrate. The risk is that no third parties build a credible one and the keynote demo never gets its visual moment. The upside is total focus on what the framework actually is.

If the answer is "we are a framework, with a small inspector for live debugging": Position B. Ship a JSX-tree inspector with editable props that don't write back to source. The risk is being half-pregnant — having just enough visual surface that people demand more, then resenting that we don't ship more. The upside is a useful debugging tool that doesn't compromise the framework's identity.

If the answer is "we are an authoring product that happens to use a framework as its runtime": Position C. Build the visual editor, raise the funding to staff it, accept that the framework is the substrate beneath the headline product. The risk is everything in the "what this costs" section above. The upside is a category-defining product.

These are not technical questions. They are product-strategy and team-shape questions. The technical work in each position follows from the strategic call.

## The trap to watch for

The seductive version of this decision is "let's ship Position B now and grow into Position C over time." That's how every framework team that has ended up in Position C got there — incrementally, one feature at a time, never with an explicit decision to become an authoring product. The features are individually defensible. Together they consume the team.

If you choose Position B, the explicit *additional* commitment has to be: **we will not cross the bidirectional-sync line.** Not "we'll cross it later." Not "let's revisit in v3." *Not.* If that commitment isn't credible, Position B collapses into a slow drift toward Position C, and you might as well commit to C now and at least staff it appropriately.

Position B is only stable if the team has the discipline to keep it bounded. Some teams do. Some teams don't. The question of which team this team is, is itself part of the decision.

## Prior-art summary by precedent

Indexed by "which other framework's visual-editor stance do I want to match":

- **Want to match React, Vue, Svelte, Solid, Tauri, Electron, Flutter** (most successful frameworks): Position A.
- **Want to match React/Solid DevTools** (a debugging surface, not authoring): Position B.
- **Want to match Framer or FlutterFlow** (visual-editor-first, framework-second): Position C — but FlutterFlow is third-party, so the more honest framing is "let a third party do this."
- **Want to match Figma or Webflow** (pure authoring product): Position C, but acknowledge that you're no longer a framework company.

## Recommendation if you want one

You said don't choose, so I won't. But I'll flag where the trade-offs lean.

Position C is not viable for the team as currently scoped. The honest answer to Position C is "raise a Series A, hire 30 engineers over 18 months, accept that the desktop framework becomes the substrate of an authoring product." That's a different company. If you want to make it that company, that's a strategic decision, not a roadmap decision.

Position B is the seductive middle. It's also the position where most "framework with visual editor" projects have died, because the bidirectional-sync line gets crossed inadvertently and the project goes Position C without ever choosing to. Position B is only safe if the team draws a hard line.

Position A is the boring choice. It's also what every successful framework has done. The risk of Position A is missing a market moment if visual-editor-based authoring becomes the dominant mode in the next five years. That's a real risk. It's also a risk that gets mitigated by *third parties building on the stable substrate the framework already commits to* — which is what `llm-friendliness-as-strategy.md` argues we're building anyway.

The default for v1.0 is Position A. The decision to revisit might land on Position B in v1.x or v2. Position C is not on the table for the current team shape. Tell me your call and I'll write it through the rest of this epic and into `10-devtools-and-testing/` and `06-dsl/`.

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. If you go A or B, **do we publish a "build your own visual editor" guide** in the docs that describes the inspector wire protocol, the AST shape, and the recommended approach for third parties? Cost is low; helps the ecosystem story. Probably yes.
2. If you go B, **does the inspector ship inside `carbon dev` or as a separate app?** Inside is simpler; separate app is more flexible (could attach to a release build for support workflows). Probably inside for v1, with a "could split later" understanding.
3. If you go B, **what's the type-driven prop-editor story?** The inspector reads the typed declarations from `codegen-from-manifests.md` and renders an appropriate editor per type. This is the right architecture but adds work.
4. If you go C, **the funding question.** Position C is not staffable on the current team. Discussing the engineering plan without discussing the funding plan is dishonest.
5. If you go C, **the "framework versus authoring product" identity question.** This bleeds into `00-the-frame/what-we-are.md` and would force a rewrite of the project's positioning. That's not a small change.

These can wait until you've picked.
