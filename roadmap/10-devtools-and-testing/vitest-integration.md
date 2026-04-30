# Choice: build on top of Vitest, fork Vitest, or roll our own?

A framework that can't be tested won't be adopted. React's adoption owes more to Jest + Testing Library than people credit. Flutter's `flutter test` with golden images is one of the most-cited reasons teams pick it over React Native. Carbon-native has no test story today — per-crate Rust unit tests in the kernel and a couple of integration tests for the plugin loader, and that's it. The demo apps have zero automated coverage. The first time a regression sneaks through, we won't catch it until a user reports it.

The unique constraint is that **jsdom is meaningless here.** There is no DOM. There is no `outerHTML` to snapshot. The story has to be designed from the scene graph up. So whatever we ship, it can't be "just use Jest with jsdom." Something has to know about Solid + tiny-skia + the carbon scene graph.

The question is whether we build that something on top of Vitest (custom environment + custom transformer + custom matchers, no fork), fork Vitest, or write our own runner. This file lays out the options. **It does not pre-decide.** Tell me your call and I'll write the consequences across `golden-image-tests.md`, `inspector-panels.md` (where E2E and the inspector protocol overlap), and `15-documentation-and-onboarding/`.

## What "testing infrastructure" actually has to do

Before evaluating runners, get clear on the workload. Carbon-native testing has five categories:

1. **Unit tests** — pure-JS tests of utility functions, Solid composables, helpers. Same shape as any other JS unit test. Doesn't need a renderer or a kernel.
2. **Component tests** — `mount(<Counter />)`, query the resulting tree, simulate user events, assert state. Needs the framework's reactivity to be running, needs a scene graph (real or mocked), needs query helpers.
3. **Golden-image tests** — render to a CPU-rasterized surface, compare pixels (perceptually) against a stored PNG, fail on mismatch. `golden-image-tests.md` covers the details. Needs a deterministic rasterizer.
4. **Plugin / FFI mocks** — replace plugin call dispatch with mocks at test time, so component tests don't depend on real plugins being loaded. Needs a hook into the IPC dispatch path.
5. **E2E tests** — spawn a real `carbon-mini.exe` in a child process, drive it via the inspector protocol, assert on scene-graph state and pixels. Cross-process. Cross-OS. Slowest layer.

The first four are fast (in-process, no kernel spawn). The fifth is where Playwright comparisons begin and end — Playwright drives a browser; carbon's E2E drives a kernel.

The runner has to handle parallelism (so a 1000-test suite finishes in seconds, not minutes), watch mode (re-run on save), coverage, IDE integration (the "run this test" button in VS Code), TypeScript and ESM, sourcemaps. All of these are commodity table-stakes; building them from scratch is a multi-quarter effort that produces nothing the user values directly.

## Option A: build on top of Vitest (custom environment + transformer + matchers)

The proposal in the source material. v1.0 ships:

- A **`@carbon/testing/environment` Vitest environment** that boots a headless Char (the framework runtime layer) plus an in-process tiny-skia surface. This replaces jsdom. Configured via `vitest.config.ts → test.environment = "@carbon/testing"`.
- A **transformer** that runs the carbon Babel pass before Vitest's TS handling. So `nativeFn`, `draw`, etc. lower in tests the same way they do in production. This is critical — the `babel-jest` users who skipped this step learned the hard way that "tests pass against a different code path than production" is a recipe for tests that pass while the app breaks.
- **Custom matchers** added to Vitest's `expect`: `toHaveSceneNode`, `toMatchGolden`, `toHaveCalledNative`, `toBeReactivelyConsistent`. These are thin wrappers around the carbon-specific assertion logic.
- A **component testing API** (`@carbon/testing/component`): `mount(<Counter />)`, `screen.getByRole("button", { name: "+" })`, `fireGesture.tap(node)`. Mirrors Testing Library's philosophy, speaks scene-graph instead of DOM. `getByRole` works because every node has an accessibility role (per `07-renderer/accesskit-strategy.md`).
- A **plugin/FFI mocking layer** (`@carbon/testing/ffi-mock`): `mockPlugin("clipboard", { read: async () => "..." })`. Internally swaps the runtime's invoke dispatcher for a mock; no Rust ever loads.

**What it buys:**
- Vitest already solves parallelism, watch mode, coverage, IDE integration, ESM, TypeScript, snapshots, mocking, and a dozen other commodity pieces. We don't reinvent any of them.
- Vitest is the current standard in the JS ecosystem. Developers don't have to learn a new test runner; they bring their existing Vitest knowledge and add carbon-specific matchers on top.
- IDE integration is free. The "Test Explorer" panel in VS Code, Cursor, JetBrains — they all already understand Vitest. Carbon tests show up there with no extra plumbing.
- Updates to the runner come from upstream. We get parallelism improvements, coverage improvements, and ESM polish for free. Vitest's pace of development is fast.
- The AI-coding tools (Cursor, Windsurf) understand Vitest natively and can write Vitest tests. "Generate me a test for this component" works without prompt engineering.
- Documentation cost is small. We document our environment, transformer, matchers, and component API; everything else points at Vitest's docs.

**What it costs:**
- We're coupled to Vitest's environment API. Vitest has changed its environment API twice in its lifetime, and a third time would force a (probably small) migration. Mitigation: pin a Vitest major; contribute upstream when our needs aren't met.
- Some Vitest internals leak through. If a developer files a bug "Vitest reports the test as passing but my golden didn't match," we have to triage between "Vitest bug" and "carbon matcher bug" and the line isn't always clear.
- We don't control the test-runner roadmap. If Vitest decides to remove a feature we depend on, we either migrate or fork.
- The Babel pass + Vitest transformer integration has a few sharp edges; SWC vs Babel debates inside Vitest may eventually force us to pick a side.

**Comparable projects:**
- **React Testing Library**: built on Jest. Custom queries, custom matchers. Effectively Option A. Massively successful.
- **@vue/test-utils**: built on Jest/Vitest, custom matchers, custom mounting. Option A. Standard.
- **Solid Testing Library**: built on Jest/Vitest, custom render. Option A. Standard.
- **Astro**: provides Vitest config helpers but doesn't fork. Option A.
- **Tauri**: doesn't have a test framework of its own; tests use whatever JS test runner the user picks. Option A by default.
- **Svelte**: `svelte-testing-library` on top of Jest/Vitest. Option A.

The pattern is overwhelming. Every successful framework in this space rides Vitest or Jest as a runner and contributes a domain-specific layer on top.

**Effort:** roughly 6 weeks per the triage synthesis (DEV-2). Phasing:
- Week 1-2: Vitest custom environment (boot Char + tiny-skia surface in the test process). Transformer.
- Week 3: component testing API (`mount`, `screen`, `fireGesture`).
- Week 4: plugin/FFI mocks.
- Week 5-6: golden-image matcher (`toMatchGolden`), goldens infrastructure (per `golden-image-tests.md`), docs.

E2E (spawning a real kernel, driving via inspector protocol) is a separate slice that depends on `inspector-panels.md` shipping. Probably another 2-3 weeks, scheduled after the inspector lands.

## Option B: fork Vitest

Take Vitest's source, make it ours, modify whatever we want.

**What it buys:**
- Total control. We can change anything; we never wait for upstream.
- We can optimise the runner for our specific patterns (e.g., a test process that pre-boots Char and reuses it across tests, instead of bootstrapping per-file).
- We can ship a single carbon-branded test tool. "Just install carbon" is what the user does; no separate Vitest install.

**What it costs:**
- We inherit Vitest's entire codebase, including the parts we don't want to maintain (snapshot serialisers, parallel runners, watch mode, etc.). Tens of thousands of lines.
- Updates from upstream don't come for free anymore. Either we re-merge from Vitest's main branch (painful, perpetually) or we diverge (painful, eventually).
- IDE integrations break. VS Code's Vitest plugin recognises `vitest` (the binary, the package, the config shape); our fork either keeps the same names (forking-but-pretending-not-to) or changes them (forking-and-losing-IDE-integration). Both are bad.
- Documentation cost balloons. We're now responsible for explaining everything Vitest does, in our docs, in our voice, with our examples.
- Contributor pool shrinks. JS developers who'd contribute a feature to Vitest aren't going to contribute the same feature to Vitest-but-also-carbon-fork.

**Comparable projects:**
- **Bun's `bun test`**: their own runner from scratch, justified because Bun ships a runtime. Carbon doesn't ship a runtime; we don't have the same justification.
- **Deno's `deno test`**: same story as Bun.
- **The various Jest forks** (Lerna's bundled test runner, Yarn's playground forks): all eventually died or rejoined upstream.

Successful forks in this space are vanishingly rare. The most common outcome is "we forked, regretted it, spent two years rejoining."

**Effort:** very large. Forking is fast (`git clone` and rename); maintaining a fork that diverges is a full-time job indefinitely.

## Option C: roll our own test runner

The maximalist version of Option B. Don't fork Vitest; write a runner from scratch optimised for carbon's specific testing needs. Probably TypeScript on Bun (matching the existing CLI architecture).

**What it buys:**
- Optimised runner shape. We can pre-boot Char + tiny-skia once per worker process and reuse across tests, getting effectively-zero per-test overhead. This is the only real argument for Option C.
- Zero dependencies on upstream. We never have to react to Vitest's API churn.
- A bespoke runner can integrate with the inspector protocol natively for E2E tests, without the awkwardness of "Vitest spawns a child process, the child process talks to the inspector."

**What it costs:**
- Multi-quarter effort to ship parity with Vitest's commodity features. Parallelism alone is weeks. Coverage is weeks. Watch mode with proper file-watching invalidation is weeks. IDE integration is months (one extension per IDE).
- We become the maintainer of a test runner forever. Bug reports in carbon include test-runner bugs that aren't actually carbon-specific, and we have to fix them.
- Adoption friction. "Switch from Vitest to our test runner" is a request developers may decline. Some teams have hundreds of existing Vitest tests they'd have to migrate.
- AI-coding tools don't know our runner. "Generate a test for this component" produces Vitest output that doesn't run.
- Marketing problem. "Carbon-native: the framework so opinionated it has its own test runner" is a positioning that drives some users away.

The only scenario where Option C makes sense is "Vitest is fundamentally incompatible with our needs and we've proven it." We have not proven it. We have not even tried Vitest yet. Picking Option C without trying Option A first is bad engineering process.

**Effort:** 6+ months for parity with Vitest's commodity features, plus indefinite maintenance.

## What the source material recommends

`carbon-ideas/production/ecosystem/02-testing.md` is unambiguous: "Recommendation: build *on top of* Vitest, do not fork. Bun and Deno wrote their own test runners — justified for them because they ship a runtime; Carbon does not." That's a direct Option A.

The triage synthesis (DEV-2) endorses the same: "Build on top of Vitest, do not fork." Effort estimate: L (6 weeks). Priority: P0. Version: v0.5 (env + component + plugin mocks), v1.0 (goldens + basic E2E), v1.x (Windows goldens + AX assertions).

## What "ride existing tools" means in practice

The project-wide principle is: **ride existing tools wherever they fit, only build our own where they genuinely don't.** Vitest fits. The pieces it doesn't cover (carbon-specific environment, custom matchers, scene-graph queries) are exactly where we add value. The pieces it covers well (parallelism, watch mode, coverage, IDE integration) are exactly where we shouldn't reinvent.

Compare the "ride existing" decisions across the roadmap:

- **Vitest yes** (this file): Option A.
- **AccessKit yes** (`07-renderer/accesskit-strategy.md`): use the Rust ecosystem's accessibility crate; don't write our own.
- **CDP shape yes** (`cdp-shape-question.md`): adopt the protocol envelope; supply our own content.
- **tiny-skia yes** (`07-renderer/`): use a proven CPU rasterizer; don't write one.
- **rquickjs yes** (`00-the-frame/`): use the binding crate; don't reimplement.
- **Babel yes for now** (`05-build-pipeline/babel-vs-swc-question.md`): keep Babel; the SWC migration is a separate decision.

The pattern is: differentiate where carbon-native does something genuinely different (scene graph, capability codegen, kernel size); use the ecosystem where the work is commodity.

By the same logic, picking Option B or C in this file would be inconsistent with the rest of the project's decisions. That's not a knockdown argument — there could be a reason — but the reason needs to be stronger than "we want full control."

## What revisiting this looks like

Two checkpoints:

**At v1.0 ship**: is the Vitest integration's pain budget tolerable? If we hit Vitest API churn that costs us multiple weeks per year, that's a signal Option B/C should be reconsidered. If we hit zero or one weeks of churn per year, the bet is paying off.

**At v1.5**: is the test infrastructure being used? If reference apps reach 80%+ statement coverage with the unit + component + golden mix, the runner is doing its job. If teams are bypassing the carbon-specific layers and writing weird shape-of-DOM-but-carbon hybrids, our component API is wrong; revisit the API, not the runner.

## The question for you

**Do you want to build on top of Vitest (Option A), fork Vitest (Option B), or roll our own runner (Option C)?**

If Option A: I'll write the consequences into `golden-image-tests.md` (the matcher API specifics), into `inspector-panels.md` (the E2E driver shape), into `01-cli/command-surface.md` (does `carbon test` exist as a thin wrapper around `vitest run`, or do users invoke vitest directly? — probably both work), and into `15-documentation-and-onboarding/` (testing tutorial).

If Option B: I'd push back. The cost is large and the benefit is tiny in this space. If you want B, I'll write it up but I'll flag explicitly that this is the path against the recommendation in source material and against the rest of the project's "ride existing tools" pattern.

If Option C: I'd push back harder. Same reasoning, more so. The amount of engineering this consumes that doesn't go into carbon-specific work would, in expectation, set v1.0 back by quarters.

The recommendation in source material is Option A. The recommendation here is "you decide and tell me." The Vitest answer is the boring answer; in this domain, boring is usually right.

## Open sub-questions, downstream of this

Whatever you pick, these need answers next:

1. **Does `carbon test` exist as a CLI verb, or do users invoke `vitest` directly?** Probably both work. `carbon test` becomes a thin wrapper that invokes Vitest with the carbon environment pre-configured; advanced users can also `vitest run` if they prefer. Decide if this is in v1.0 or v1.x.
2. **Coverage tooling**: Vitest uses `c8` or `v8` coverage. QuickJS doesn't produce V8 coverage data. Either we accept "no JS coverage in tests run against the kernel" (only against the pure-JS path) or we build a QuickJS-side coverage instrument. v1.0 likely punts.
3. **Snapshot serialisers** for scene-graph nodes. Vitest's `toMatchSnapshot` works on stringified output; we need a serialiser that turns a scene-graph node into a stable text representation. Small piece of work.
4. **Reactivity fuzzing**: a property-based test suite that constructs random signal graphs and asserts glitch-freedom and termination. Solid had bugs here for years; pre-empt them. Not strictly Vitest-specific; a `@carbon/testing/reactivity-fuzz` package.
5. **CI matrix shape**: Linux + macOS + Windows × Node-LTS, plus one Rust-plugin and one Zig-plugin compile per CI run to catch SDK regressions. Specifics live in `16-performance-baselines/`.
6. **Determinism**: Time, randomness, animation, font fallback, GPU vs CPU — all have bitten Flutter's golden tests. Address each explicitly. Mock `Date.now`, seed PRNG, pin fonts, force-CPU; these are package-level concerns.

These can wait. The runner choice above is the v1.0 commitment to make first.
