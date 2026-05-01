# 10 — Devtools and testing

This epic is the difference between "the framework works for the people who built it" and "the framework works for everyone else." Without devtools, the developer experience caps at staring at `console.log` output in a terminal and squinting at pixel-diffed screenshots. Without testing infrastructure, every refactor is a roll of the dice, and the third time someone breaks the same thing in the same way you stop being able to ship at all.

These are not glamorous initiatives. Nobody picks a framework because of its devtools or its test runner. But almost everyone *abandons* a framework when its devtools force them back to `printf`-style debugging and its test runner is "set up your own jsdom replacement and pray the snapshots are stable." The bar isn't "best in class." The bar is "doesn't make a developer regret choosing carbon-native at the moment they're ten levels deep into a stale-signal bug at 11pm on a Tuesday." That bar is much higher than it sounds, and we are nowhere near it today.

## Where we are right now

Almost nothing exists. There is no inspector. There is no scene-graph viewer. There is no reactivity dependency graph. There is no IPC log. There is no frame timeline. There is no `carbon dev --inspect`-shaped websocket. There is no Vitest environment for carbon apps. There is no golden-image test machinery. There is no headless render mode. There is no tsserver plugin. There is no LSP. There is no `@needs` permission-drift diagnostic that an editor can surface. There is no Tracy zone wired into `carbon-mini`. There are per-crate Rust unit tests in the kernel and a couple of integration tests for the plugin loader; the demo apps have zero automated coverage.

That is the honest snapshot. When we say "v1.0 needs devtools and testing," we are not talking about polishing something that mostly works. We are talking about building it from zero against a v1.0 deadline that is also building a binary-size story, a security story, a distribution story, and a docs site in parallel. The right framing is: which slices of devtools and testing do we ship at v1.0 to clear the embarrassment threshold, and which do we honestly defer to v1.x or v2 without pretending otherwise.

## The three premises this epic rests on

Three things are doing load-bearing work for every file in this folder. If any of them is wrong, the rest of the plan is wrong.

The first premise is that **carbon-native owns the entire stack from JS to pixels, and that ownership is an asset, not a liability, when it comes to introspection.** Tauri inherits Chrome DevTools for free because the UI lives in a webview and Chrome DevTools is what attaches to webviews. Carbon-native doesn't get that for free — there is no webview — but in exchange we own the scheduler, the scene graph, the layout tree, the paint pipeline, and the IPC chokepoint. An inspector that we build can show signal → effect → scene-graph mutation → paint as one causal chain in a way that React DevTools cannot, because React DevTools can't see the DOM diff that React produced let alone the layout and paint that the browser did downstream of it. SwiftUI's preview tooling is the closest analogue. The argument for "build our own inspector" is that the unique-to-Carbon view we can offer is genuinely better for the genuinely-unique problems Carbon developers will hit. The cost is that we're building it from scratch.

The second premise is that **the wire shape is more important than the content.** If the v1.0 inspector ships with four panels and a Carbon-specific JSON-RPC protocol that we invented, every piece of devtools tooling we ever build has to be Carbon-specific by construction — Chrome DevTools never attaches, the VS Code JS debugger never attaches, Playwright's tracer never attaches, every adapter is a one-off. If instead the wire shape is CDP (Chrome DevTools Protocol) — domains, JSON-RPC over WebSocket, semver-versioned, with a `Carbon.*` namespace for our extensions — then in v2 the Chrome DevTools front-end attaches at zero additional cost because that's the protocol it speaks. This is a strategic-optionality move with a small upfront tax; it lives in `cdp-shape-question.md` as a CHOICE because the upfront tax is real and we shouldn't pretend it isn't.

The third premise is that **we ride existing tools wherever we can and only build our own where the existing tool genuinely doesn't fit.** Vitest yes, jsdom no (jsdom is meaningless for carbon, but Vitest's runner, watch mode, parallelism, IDE integration, and ESM support are great and we'd be silly to fork them). AccessKit yes (in `07-renderer/`). CDP shape yes. Time-travel debugging no for v1 (the scheduler isn't centralised enough yet, and the implementation cost is L for a feature that 5% of developers will use). Standalone LSP probably yes for v1.x but not v1.0 (tsserver-plugin handles 95% of editors; the remaining 5% can wait). The temptation to build everything from scratch is strong, particularly when "we own the stack" is a frame you've internalised. Resist it. Each thing built from scratch is a thing we have to maintain, document, and not regress.

## What this epic covers

Two interrelated surfaces.

The first is the **inspector and devtools surface**: what panels ship at v1.0, what wire protocol they speak, where the agent code lives in the kernel, how the inspector front-end is built (and yes, it is dogfooded in carbon — a Solid + JSX + tiny-skia app that introspects a different process running carbon, which is the single best dogfooding opportunity the project has). Time-travel and remote-SSH inspection are explicitly v2; they live in the v2 docs and are not promised at v1.

The second is the **language tooling and testing surface**: the `plugin.toml → .d.ts` typegen pipeline, the tsserver plugin that surfaces `nativeFn`/`@needs` autocomplete and permission-drift diagnostics, the question of whether to also ship a standalone LSP for Helix/Zed/Neovim users, the Vitest environment that makes `render(<App />)` work without a DOM, the golden-image testing infrastructure that catches paint regressions, and the Tracy + `tracing` integration that makes "performance regressed" an actionable claim instead of a feeling.

## Files in this epic

The first three are about the inspector. The next two are about language tooling. The next two are about testing. The last is about runtime profiling and tracing.

- **`inspector-panels.md`** — feature brief. The four v1 panels: scene-graph inspector, reactivity dependency graph, IPC log, frame timeline. What each shows, what data the agent collects, what the front-end looks like, and which features we are explicitly deferring (time-travel, scene-graph diff over time, GPU memory integration, remote inspection over SSH). The inspector front-end is itself a carbon app.
- **`cdp-shape-question.md`** — **CHOICE.** Commit to a CDP-shaped JSON-RPC over WebSocket wire protocol now (with our content under `Carbon.*` extension domains and the relevant CDP-standard domains where we genuinely overlap) versus invent our own protocol shape. The upfront tax is small; the v2 strategic optionality (Chrome DevTools attaches for free) is large. The decision is not pre-made.
- **`tsserver-plugin.md`** — feature brief. A VS Code extension that loads a tsserver plugin via `compilerOptions.plugins`, intercepts the language service for `nativeFn`/`@needs` constructs, surfaces autocomplete from the plugin manifest, and shows permission-drift diagnostics inline. Connects to `05-build-pipeline/type-generation.md`.
- **`lsp-strategy.md`** — **CHOICE.** Standalone LSP for editors that don't load tsserver plugins (Helix, Zed pre-extensions, Neovim minimalist setups). Ship at v1.0, ship at v1.x, or never? The critical detail is that the diagnostics engine is ONE library, called from Babel, the tsserver plugin, the LSP if it exists, and CI lint. ESLint made the opposite mistake — three different rule engines that drifted from each other. We will not.
- **`vitest-integration.md`** — **CHOICE.** Build on top of Vitest (custom environment, custom transformer, custom matchers — no fork) versus fork Vitest versus roll our own runner. The recommendation in the source material is build-on-top, which matches the "ride existing tools" theme. The CHOICE-shape file lays out why someone would still consider the alternatives.
- **`golden-image-tests.md`** — feature brief. SSIM-based golden-image bank with a bundled fixed font set, a deterministic CPU rasterizer (free given tiny-skia), and per-OS goldens for the 5% of cases where platform compositing genuinely differs. Cross-references `07-renderer/headless-and-snapshot-tests.md`.
- **`tracing-and-profiling.md`** — feature brief. Cross-references `02-binary-size-and-cold-start/tracy-instrumentation.md`. Per-frame Tracy zones, plugin-side opt-in zones, the `tracing` crate for structured logs (rotating to disk, no telemetry endpoint), and the `--debug` flag for runtime detail. The dev story for "this app is slow and I need to know why."

## What this epic deliberately does NOT cover

- **The build cache and incremental rebuild story.** That's `05-build-pipeline/build-cache.md`. The dev loop's responsiveness depends on the build cache, but the cache itself is a build-pipeline topic.
- **The `--inspect` socket lifecycle and CLI flags.** The CLI behaviour around `carbon dev --inspect`, port selection, localhost-only binding, and so on lives in `01-cli/dev-loop.md`. This epic owns what's *on* the wire; the CLI epic owns what binds the wire.
- **Performance baselines as a CI gate.** That's `16-performance-baselines/`. This epic's profiling story produces the data; turning regressions into CI failures is downstream.
- **Plugin-side observability hooks** (the per-plugin Tracy zones, the per-plugin `tracing` spans). Mostly a plugin-SDK topic; lives in `03-plugin-system/observability.md`. We touch the kernel-side hookup here but the SDK shape lives there.
- **AI-assisted devtools** (LLM-generated tests, draw-from-screenshot, capability-suggestion). Lives in `14-ai-and-tooling/`. Out of scope here even though the manifest-driven nature of carbon's DSL makes it a natural fit later.
- **Custom devtools panels exposed by plugins** (the `devtools.panel` capability). v2 territory.

## Reading order

If you want to make any decision in this epic, start with `cdp-shape-question.md`. It is the load-bearing choice — every other file gets simpler if you commit to CDP, more complex if you don't. After that, `inspector-panels.md` describes what content rides on the wire.

If you're focused on the language-tooling side, start with `tsserver-plugin.md`, then `lsp-strategy.md`. The shared diagnostics engine is the architectural punchline; both files reference it.

If you're focused on testing, start with `vitest-integration.md`, then `golden-image-tests.md`, then `tracing-and-profiling.md`. They build on each other.

## Status snapshot

Working today: nothing in this epic. Tracing is provided by the `tracing` crate inside the kernel but no zones are wired up; logs go to stderr. Tracy is not integrated. Vitest does not have a carbon environment. There is no inspector. There is no tsserver plugin. The `dev --inspect` flag is reserved in the CLI surface but the server it would start does not exist.

Missing today: everything else in this epic.

The biggest open decision is `cdp-shape-question.md` — the strategic-optionality call. The biggest pile of greenfield work is the inspector itself (about 8 weeks for the four v1 panels, dogfood front-end included). The biggest piece of foundation work that unblocks the rest is the shared diagnostics engine in `tsserver-plugin.md` + `lsp-strategy.md` — once that exists, everything else (Babel-time diagnostics, editor diagnostics, CI-lint diagnostics) speaks the same language.

The single highest-leverage item across the whole epic is probably the Tracy + frame-timeline pair. It's what turns "the app feels slow" into "frame 1402 spent 8 ms in layout because the table re-layouted on every signal write," which is a difference between "we should look at this someday" and "I can fix this in 20 minutes." Most of the v1.0 commitments in `02-binary-size-and-cold-start/` and `16-performance-baselines/` get vastly easier once the profiling story exists.

## Open sub-questions

These are the cross-cutting questions that don't belong in any single file but matter for the epic as a whole:

1. **Do the inspector panels ship as a separate downloadable app, or are they bundled into the CLI binary?** A separate app means a separate download but a richer UI; a bundled-into-CLI inspector means `carbon inspect` Just Works without an extra install but the inspector UI has to fit in the CLI binary's size budget. Probably separate, but the call hasn't been made.
2. **Is the inspector available in production builds at all, or only dev?** v1.0 default: dev-only, period. v2 might add a signed-token-gated production endpoint (per `production/v2/06-devtools-v2.md§6.4`). Not a v1 commitment.
3. **Do we publish the CDP-shape extensions as a standard third parties can implement against?** "Other tools speak Carbon's CDP extensions" is a v2 ecosystem question. v1 is internal-tooling-only.
4. **What's the testing story for the inspector itself?** The inspector is a carbon app; it can be tested with the same Vitest + golden-image infrastructure. But "the test infrastructure tests the test infrastructure that tests itself" has obvious circular-dep risks. Plan for a separate-process test harness early.
5. **Where do plugin-author devtools panels live in v1?** The `devtools.panel` capability is v2 in the source material. For v1, plugin authors who want their own panel get a `tracing` span and an IPC log line; that's it.

These don't block any of the per-file decisions. They're the ambient questions someone will raise the second the work starts.
