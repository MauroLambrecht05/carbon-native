# Rejected AI features

This is the file we point at when someone — a contributor, a partner, an investor, a future version of the team — proposes an AI feature and asks why we don't ship it. Each entry is a feature that's been seriously proposed somewhere in the source material (`carbon-ideas/production/roadmap/08-ai-and-tooling.md`, `carbon-ideas/production/long-roadmap/04-v4.md`, scattered other places), with a one-line reason it's not first-party scope.

The structure is deliberate: short reasons, no debate, easy to point to. If a particular rejection turns out to be wrong later, that's what versioning is for; we'd write a new file overriding this one. But the default for v1, and the default for the foreseeable horizon past v1, is that none of these features ship from the carbon-native team.

The criterion for "should this be first-party?" comes from `llm-friendliness-as-strategy.md` and is restated here for convenience: **a feature is first-party only if it would be on the roadmap regardless of AI hype.** Features that exist *because* of AI hype are rejected; features that exist anyway and happen to be AI-relevant are accepted. The rejected list is, by definition, the features in the first category.

## How to read this file

Each entry has the same shape: name of the feature, where it was proposed, what it does, the one-line reason we don't ship it. Some entries have a sentence or two of elaboration where the reason isn't obvious. None has a long discussion — that's what the README and the strategy file are for.

The entries are grouped by the *kind* of rejection: code generation, design tooling, runtime AI features, training/data features. Within each group, ordering is roughly "most likely to come up in conversation" first.

## Code-generation features (rejected)

### `carbon ai create`

Proposed in: `carbon-ideas/production/roadmap/08-ai-and-tooling.md§E` (plugin scaffolder), implicitly in `04-v4.md§v4.1`.

What it would do: a CLI subcommand that takes a natural-language prompt ("a markdown plugin that reads files and emits HTML") and produces a working scaffold — `plugin.toml`, Rust source, capability declarations, the `native fn` bindings.

Why we don't ship it: **the framework team is not in the LLM-product business.** Inference costs money, prompt engineering is its own discipline, model quality changes monthly, and the result is a feature whose maintenance cost dwarfs its strategic value. Cursor, Copilot, Continue, and Claude Code already do this kind of scaffolding against any framework with good types and docs — which is what the substrate strategy delivers. Adding `carbon ai create` competes with their feature without out-competing it.

The longer version: this is exactly the feature the source material is most enthusiastic about, because it demos beautifully. It's also the feature that is most certainly the wrong work for this team. Any user who wants AI-assisted scaffolding can run their preferred coding assistant against `carbon create empty-app` and ask it to fill in the gaps. The result will be at least as good as what the framework team could ship, and the framework team won't be paying inference costs or maintaining a model integration.

### Schema-constrained code generation

Proposed in: `carbon-ideas/production/roadmap/08-ai-and-tooling.md§B` (option 3).

What it would do: feed the `plugin.toml` and capability schemas to an LLM as JSON-schema constraints during generation, so the model can only produce structurally valid `native fn` declarations and `@needs` clauses.

Why we don't ship it: **this is an LLM-provider concern, not a framework concern.** Constrained decoding (JSON-schema-mode, function-calling APIs, tool-use grammars) is something every major model provider now offers; the framework's contribution is publishing the schema (which we do anyway, per `llm-friendliness-as-strategy.md`). Once the schema is published, any third-party tool that wants to use it for constrained generation can. The framework adding a wrapper around someone else's provider's constrained-generation API doesn't deliver more value than just publishing the schema.

### `@needs` suggester

Proposed in: `carbon-ideas/production/roadmap/08-ai-and-tooling.md§E`.

What it would do: watch the developer's edits, detect when they call an FS API or a network API, and suggest adding the matching `@needs(...)` declaration before the build fails.

Why we don't ship it: **this is a tsserver plugin, not an AI feature.** The capability codegen described in `04-security-and-capabilities/capability-codegen.md` and `05-build-pipeline/type-generation.md` already produces typed declarations that are surfaced as compile errors when a `@needs` is missing. The "AI" version of the suggester would do approximately the same thing with worse UX, slower response, and ongoing inference costs. The deterministic compile error is better. We ship the deterministic version and stop.

If a third party wants to layer an AI explanation on top of the compile error ("here's why this `@needs` is required, in plain English"), they can. That's a Cursor feature, not a framework feature.

### Test scaffolder

Proposed in: `carbon-ideas/production/roadmap/08-ai-and-tooling.md§E` ("Test scaffolder").

What it would do: from a `native fn` declaration, generate property-based tests automatically — derive input distributions from the typed signature, run them against the function, surface failures.

Why we don't ship it: **this is a property-based-testing tool, not an AI tool.** The Rust ecosystem has `proptest` and `quickcheck`; the JS ecosystem has `fast-check`. Each does this without an LLM. Carbon-native's test story (`10-devtools-and-testing/vitest-integration.md`) integrates with `fast-check` against the typed plugin surface — same outcome, no inference, deterministic, debuggable.

The AI-version of this feature would be slower, costlier, and produce tests that are harder to reason about. The non-AI version is better in every measurable dimension. We ship the non-AI version.

### Prompt-template plugins

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.1` ("Prompt templates as plugins").

What it would do: ship domain-specific prompt packs (CRUD scaffolds, dashboard templates, settings-screen templates) as installable plugins that drive an in-framework AI codegen pipeline.

Why we don't ship it: **prompt engineering is not framework engineering.** Maintaining prompt packs requires expertise in prompt engineering, evaluation pipelines, model-version compatibility, and ongoing tuning as model behavior shifts. None of that is the framework team's competence. Any prompt pack that exists in the repo immediately becomes "the official prompt pack" and accumulates support load forever. Better to publish the substrate (types, schemas, docs) and let prompt-pack authors host their own packs in their own repos.

## Design-tool features (rejected)

### Visual editor with bidirectional source sync

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.0`.

What it would do: a canvas-based visual editor with drag-to-edit, drag-to-reparent, drag-to-resize, where edits write back to TSX files via an AST-patch pipeline. Source code and visual canvas are equivalent representations of the same design.

Why we don't ship it: **multi-year project that turns the framework team into an authoring-product team.** See `visual-editor-question.md` for the full discussion. This is the highest-stakes rejection in the whole epic; it's listed here as a pointer to that file. The short reason: this single feature is more work than the entirety of the rest of the v1 roadmap combined, and it would require staffing the team like an authoring-product company instead of a framework company.

The decision in `visual-editor-question.md` may eventually land at "ship a small JSX-tree inspector" (Position B). It will not land at "ship the full bidirectional-sync visual editor" (Position C) at any point that's visible from where the team currently is.

### Figma round-trip

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.3` (component-from-Figma import; round-trip lint).

What it would do: a Figma plugin that pushes Carbon components to Figma and pulls Figma components back into Carbon, with token references intact, with a round-trip lint surfacing divergence.

Why we don't ship it: **Figma's plugin API moves; Sketch's file format is owned by a company in decline; Penpot is small.** Each integration is 3–6 person-months for v1, and ongoing maintenance is "however much Figma decides to break in their next release." The framework team would be spending a substantial fraction of its capacity on a feature that benefits a narrow audience (teams that have both a Figma workflow and a Carbon project). If a market for this exists, a third party — likely a designer-tools-focused startup — will build it better than we would.

A milder version could exist: publishing a documented "design-token JSON schema" so that any tool (Figma plugin, Sketch plugin, custom build script) can produce a token file that Carbon ingests. That belongs in `15-documentation-and-onboarding/` or `06-dsl/` if it ships, not here, and it does *not* require a Figma integration on the framework's side.

### Sketch round-trip

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.3`.

Same reasoning as Figma round-trip, with the additional point that Sketch is a closed product whose market position has been declining since Figma's launch. Building integration against a tool whose runway is uncertain is bad engineering economics.

### Component-from-Figma import

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.3`.

What it would do: select a Figma frame, click "import to Carbon," get a working component with token references intact.

Why we don't ship it: **conversion fidelity is fundamentally lossy and expensive.** Tools like Anima, Locofy, and Builder.io have spent years on this and the result is approximate, not exact. The output is "a starting point a developer hand-cleans," which is not what users are sold. The "import to Carbon" feature would either undersell (the result needs hand-cleaning) or overpromise (the result is treated as exact and the developer ships bugs from conversion artifacts). Both outcomes are bad.

If a third-party builds this against carbon-native's stable substrate, that's their call. The framework team doesn't build it.

### Brand-pack distribution

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.3` ("Brand-pack distribution").

What it would do: ship design systems as plugin-installable token packs. `carbon plugin add @brand/acme-corp` gets you the Acme Corp design tokens.

Why we don't ship it: **this is an ecosystem question, not a framework question.** The plugin distribution format (`03-plugin-system/distribution-format.md`) supports arbitrary plugins; if someone wants to ship a token-pack plugin, the substrate is already there. The framework team curating which token packs are "blessed" is a brand-management activity that doesn't belong in a framework's scope.

## "Draw from screenshot" features (rejected)

### `draw {}` from screenshot

Proposed in: `carbon-ideas/production/roadmap/08-ai-and-tooling.md§E` ("`draw {}` from screenshot").

What it would do: paste an image, get a `draw {}` block (vector ops with parameters) approximating it. Schema-constrained generation against the draw-block grammar.

Why we don't ship it (1): **the source material that proposed it is talking about a `draw {}` block syntax that we're killing.** The DSL decision in `06-dsl/draw-blocks-question.md` (referenced in the triage as decision 2.1) drops `draw` blocks for v1. So the feature is proposing tooling for a syntax we're not shipping.

Why we don't ship it (2), even if the DSL kept `draw {}` blocks: **screenshot-to-vector is a hard ML problem with multiple specialized companies (Anima, Builder.io, Galileo) competing on it.** Carbon-native's framework team would be playing in a domain where it has no comparative advantage, against incumbents with millions of training-image-pairs and dedicated ML teams. The result would be a worse version of what better-resourced teams ship.

### Screenshot-to-component

Generalized version of the above. Same rejection. Same reasoning.

### Layout-from-wireframe

Variation: paste a low-fidelity wireframe sketch, get a Carbon component layout. Same rejection. Same reasoning. Specialized companies with ML teams do this better.

## Runtime AI features (rejected)

### Deterministic replay for AI training

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.4` ("AI training corpus").

What it would do: every part of the runtime — clocks, RNG, timers, scheduler — is virtualizable. Sessions are recorded as portable bundles. With user consent, replays feed model fine-tuning so that domain-specific AI improves with usage.

Why we don't ship it: **the cost is paid by every app, the benefit is paid out to a narrow slice.** The deterministic-runtime instrumentation is a substantial performance and complexity cost paid by every app that ships. The benefit (a training corpus for domain-specific AI improvement) is paid out to a thin slice of users (whoever's training the domain-specific model) and is contingent on a business model the framework doesn't have (who's training? who hosts the corpus? who consents?). The benefit-to-cost ratio is bad.

Per the triage: "Cross-version-risks #6 itself flags determinism overhead. Benefit (compliance audit) is fictional." The compliance-audit framing was the original justification; the AI-training framing is downstream. Both are weak.

If a determinism story shows up in the roadmap, it'll be for `10-devtools-and-testing/` reasons (replay-based debugging, snapshot tests), not for AI-training reasons. And even there, the cost-benefit is contested — see `10-devtools-and-testing/replay-question.md` if/when that file exists.

### Session record for AI training

Subset of the above. Same rejection. Same reasoning.

### Multi-user replay for AI training

Variation that adds the CRDT collaboration substrate. Inherits all the rejections above, plus the rejection of CRDT collaboration as not-first-party scope.

## Collaboration / CRDT features (rejected, AI-adjacent only)

### Char CRDT primitives

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.2`.

What it would do: shared signals backed by a CRDT (Yjs or equivalent) so multiple users can edit the same Carbon design — and, in the AI-adjacent framing, so multiple AI agents can co-author with humans.

Why we don't ship it: **CRDT collaboration is a multi-year product on its own, with hosting, network protocols, sync infrastructure, and conflict resolution that the framework team has no business in.** The AI-adjacent framing ("AI agents collaborate via the CRDT") doesn't change the cost; it's the same CRDT infrastructure with one more user type. If a real customer needs multi-user editing, they can use a third-party tool (Liveblocks, Hocuspocus, custom server) on top of carbon-native's stable signal primitives. Carbon doesn't ship CRDT primitives; Carbon ships signals, and CRDTs can be built on top of signals.

### Multi-cursor in the editor

Inherits from "no editor" (see `visual-editor-question.md`). Inherits from "no CRDT" (above).

### Comments on nodes

Inherits from "no editor."

### Design branches with three-way AST merge

Inherits from "no editor." Also: three-way AST merge is its own research-grade computer-science problem, and the framework team is not staffed to do research-grade computer science on AST merge.

## Hosted-AI / inference features (rejected)

### Local + cloud LLM choice

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.1` ("Local + cloud LLM choice").

What it would do: a pluggable LLM provider with on-device options for privacy and cloud options for power.

Why we don't ship it: **the framework team is not running an inference business.** A "pluggable provider" interface is the surface area of an inference product, with all the support load that implies (which providers? which versions? which authentication? which fallback?). Once we ship a provider abstraction, every "but my preferred provider isn't supported" issue becomes a framework-team responsibility. We don't host inference, we don't proxy inference, we don't abstract inference. If a user wants AI features, their editor or coding assistant provides them.

### AST-patch outputs from LLMs

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.1` ("AST-patch outputs").

What it would do: the LLM returns AST patches (not raw text) which are validated and applied through the same pipeline as visual edits.

Why we don't ship it: **inherits from "no visual editor."** The AST-patch pipeline is the substrate of the visual editor (Position C). Without that, the AST-patch-based AI integration has nowhere to land. If `visual-editor-question.md` ever resolves to Position C, this becomes a sub-question of that decision; it doesn't exist as a separate first-party feature.

### Capability-aware suggestions

Proposed in: `carbon-ideas/production/long-roadmap/04-v4.md§v4.1` ("Capability-aware suggestions").

What it would do: AI-generated code that asks for a capability the app doesn't grant fails; the codegen suggests the manifest delta to add.

Why we don't ship it: **the deterministic version of this already exists.** The capability codegen surfaces missing capabilities as compile errors with clear remediation messages. An LLM operating against the typed surface gets the same information automatically. The "AI suggests the manifest delta" framing adds no value over "the compile error tells the human what to add."

If a third-party AI tool wants to read the compile error and produce a manifest-delta suggestion, that's a Cursor feature, not a framework feature.

## Things explicitly *not* on this rejection list

To clarify the line: the following are AI-relevant work that we *do* ship first-party, listed here so it's clear what's accepted versus rejected:

- **`plugin.toml → .d.ts` type generation.** See `codegen-from-manifests.md`. Accepted because it would be on the roadmap regardless of AI; AI is a beneficiary.
- **JSON-schema for `plugin.toml`, `carbon.toml`, the lockfile format.** Accepted; ships in `03-plugin-system/manifest-schema.md` and adjacent files.
- **`/llms.txt` from the docs site.** Accepted; ships in `15-documentation-and-onboarding/`. Cheap and high-optionality.
- **Possibly a JSX-tree inspector** (Position B in `visual-editor-question.md`). Accepted only if the visual-editor decision lands at B, and only with the discipline to not cross the bidirectional-sync line.
- **Stable DSL.** Accepted as a guardrail — i.e., we accept *not adding things* as a substrate strategy.

These are the substrate. Everything in this rejection file is the not-substrate.

## How to handle proposals not on this list

The list isn't exhaustive. New AI features will be proposed that aren't here yet. The decision rule is:

1. Would we ship this feature regardless of AI hype? If yes, evaluate it on its own merits in the relevant epic. If no, continue.
2. Does the framework team have specific competence to deliver this feature better than a focused product team would? If yes, consider it. If no (and the answer is almost always no for AI features), reject.
3. Does the feature compete directly with an existing product (Cursor, Copilot, v0, FlutterFlow-equivalent) where the framework team would be a worse vendor? If yes, reject and document why.
4. Does the feature lock the framework into a specific AI provider, model version, or technique that will age out within 18 months? If yes, reject.

The default answer to a new AI feature proposal is "no." The substrate strategy works because we ship a substrate, not features that compete with the products that consume it.

## Open sub-questions

1. **Do we revisit any of these rejections if the team grows or the resourcing shifts?** Probably yes for `visual-editor-question.md` Position B (possibly C with significant new resourcing). Probably no for everything else, because the strategic argument doesn't depend on team size — a 30-person team still shouldn't be running an inference business.
2. **Do we revisit if a partner offers to fund a specific feature?** Maybe, with care. The risk is that partner-funded features become a maintenance liability after the partner moves on. The default is to take the funding and use it for substrate work, not for the specific feature.
3. **Do we revisit if a real user with a real use-case asks for a specific rejected feature?** Yes. A real user with a real use-case is a strong signal. But the default response is "here's how to build it as a third-party tool against the substrate," not "we'll ship it first-party."
4. **What's the trigger for re-opening the visual-editor rejection?** A change in team shape (significant outside investment, new hires with relevant experience), a market signal (Tauri or Electron ships a credible visual editor and it changes the competitive landscape), or a customer signal (a real enterprise customer with a real budget asks specifically for this). None of these are present today.
5. **Do we publicly publish this rejection list?** Probably yes, as part of the docs. Publicly stating "we don't do this" is the most effective way to redirect feature requests. It's also a signal to potential contributors about what kind of project this is.
