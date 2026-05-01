# Quality, Correctness, Ergonomics & DX — Research Dump

> Raw research notes for synthesis. Target: identify languages/DSLs whose ideas a Tauri-like Rust+webview desktop framework should steal for quality wins.

Format per entry: **Strong at** / **Superpower** / **Tauri-fit** / **Maturity** / **Home**.

---

## 1. Strongly-typed FP languages

### OCaml
- **Strong at:** Pragmatic ML — fast compiler, strong inference, modules-as-first-class.
- **Superpower:** Module functors + polymorphic variants give zero-cost compile-time composition. Exhaustive pattern matching catches whole bug classes. Effect handlers landed in OCaml 5.
- **Tauri-fit:** Inspiration for IPC type modeling; functors map cleanly to Rust trait + associated types patterns.
- **Maturity:** Very mature (Jane Street, Tezos, MirageOS).
- **Home:** https://ocaml.org

### F#
- **Strong at:** ML on .NET with phenomenal authoring DX (computation expressions, type providers).
- **Superpower:** **Type providers** generate types from external schemas at edit time — JSON, SQL, OData all become statically-typed without codegen step. Discriminated unions + active patterns are gold-standard for modeling domain state machines.
- **Tauri-fit:** Pattern: ship a "schema provider" giving IPC commands typed bindings inside the IDE without a build step. Computation expressions = inspiration for ergonomic async/effect DSLs.
- **Maturity:** Very mature.
- **Home:** https://fsharp.org

### Haskell
- **Strong at:** Purity and laws-as-types; research hothouse running quietly in production.
- **Superpower:** Typeclasses + GADTs + `newtype` discipline; QuickCheck originated here; effect libs (`effectful`, `polysemy`) make IO partitioning explicit.
- **Tauri-fit:** Reference for capability-typed IPC: a command says in its type "I touch FS + Network", framework enforces it. Phantom-type patterns for plugin permission tokens.
- **Maturity:** Mature; sharp tooling edges.
- **Home:** https://www.haskell.org

### Roc
- **Strong at:** Pure FP with platform-as-host model — language is small, "platforms" provide effects.
- **Superpower:** **Platform model**: Roc has no built-in IO. A platform (Rust/Zig/etc.) defines what effects exist; user code is pure and substitutable. Tag unions with structural typing avoid declare-then-use ceremony.
- **Tauri-fit:** Very strong fit — a "Roc platform" mapping to the Tauri Rust core would let users write pure, hot-reloadable app logic against a framework-defined effect surface. Possibly the cleanest plugin-authoring story available.
- **Maturity:** Pre-1.0 / experimental but usable.
- **Home:** https://www.roc-lang.org

### Gleam
- **Strong at:** Friendly, statically-typed FP on BEAM (and JS).
- **Superpower:** Tiny surface area, exhaustive `case`, error-as-value `Result`, BEAM preemptive scheduling. Compiles to JS as a first-class target.
- **Tauri-fit:** Possible alternative *frontend* DSL compiling to JS — gives renderer the same correctness story as Rust core.
- **Maturity:** Stable 1.x; growing adoption.
- **Home:** https://gleam.run

### ReScript
- **Strong at:** OCaml-derived language laser-focused on JS output and React DX.
- **Superpower:** Sub-second whole-program type checks; JSX + variants give exhaustive UI state handling that TS only approximates. Excellent DCE — tiny bundles.
- **Tauri-fit:** Renderer-side language option for teams wanting strong FP types but webview shipment. JSX-to-vDOM mapping is a model for declarative UI macros.
- **Maturity:** Mature (was BuckleScript).
- **Home:** https://rescript-lang.org

### Grain
- **Strong at:** Modern functional language compiling to WebAssembly natively.
- **Superpower:** WASM-first; types + pattern matching + GC, but small runtime suitable for embedding.
- **Tauri-fit:** Plugin-sandbox candidate — load Grain `.wasm` into wasmtime/wasmer host with capability-controlled imports.
- **Maturity:** Pre-1.0; usable for hobby/early production.
- **Home:** https://grain-lang.org

### Unison
- **Strong at:** **Content-addressed code** — functions identified by hash of their AST.
- **Superpower:** No dependency hell, no broken builds from rename, immutable definitions. *Abilities* (their effect system) are first-class. Distributed compute via `Remote` ability is trivial.
- **Tauri-fit:** Content-addressing is killer for **plugin distribution and supply-chain trust** — plugin identified by hash; no name squatting, no dep-conflict. Abilities are an ideal IPC permission model.
- **Maturity:** Alpha-ish, working but small ecosystem. Unison Cloud is a real product.
- **Home:** https://www.unison-lang.org

### Koka
- **Strong at:** Effect handlers + algebraic effects in a strict, typed language.
- **Superpower:** **Row-polymorphic effects** in type signatures: `fun foo() : <io,exn,div> int`. Compiler proves total/exception-free purity. Perceus reference counting → no GC pauses.
- **Tauri-fit:** Reference design for an effect-typed IPC layer. Borrow row-polymorphic effect rows directly to model command capabilities (`<fs.read, dialog.open, http>`).
- **Maturity:** Research-grade (Microsoft Research / Daan Leijen).
- **Home:** https://koka-lang.github.io

---

## 2. Effect systems (specifically)

### Eff
- **Strong at:** Original algebraic-effects-and-handlers research language.
- **Superpower:** Effects user-defined, handlers first-class — same primitives express exceptions, generators, async, transactions, DI.
- **Tauri-fit:** Mental model for "everything is a handler" — host injects handlers for FS, network, dialog at runtime; tests inject mocks.
- **Maturity:** Research.
- **Home:** https://www.eff-lang.org

### Unison Abilities
- See Unison entry. Concretely: requires statement on functions: `'{IO, Throw}`; handlers are values composed at the boundary.

### Scala 3 capabilities (Caprese)
- **Strong at:** Capture checking — types track which capabilities a value retains.
- **Superpower:** `^` notation marks values that close over capabilities; compiler prevents leaking, e.g., a logger or DB connection past its lifetime — solves "what if a callback outlives the resource."
- **Tauri-fit:** Strong pattern: borrow-checker-like reasoning *also* applied to capability tokens (so a plugin can't squirrel away `fs.write`).
- **Maturity:** Experimental in Scala 3.x.
- **Home:** https://docs.scala-lang.org/scala3/reference/experimental/cc.html

### Effekt
- **Strong at:** Effect handlers with second-class capabilities — handlers can't escape dynamic scope.
- **Superpower:** *Lexical effect handlers* — solves the well-known control-flow weirdness of escape-able handlers; predictable performance.
- **Tauri-fit:** Closest thing to "what would Tauri's IPC handler model look like as a typed effect system."
- **Maturity:** Research / academic.
- **Home:** https://effekt-lang.org

---

## 3. Refinement / dependent types

### Liquid Haskell
- **Strong at:** Refinement types on plain Haskell — predicates checked by SMT.
- **Superpower:** Annotate `{-@ length :: xs:[a] -> {n:Int | n >= 0 && n == len xs} @-}` and SMT enforces it across call sites. Catches off-by-one and bounds bugs at compile time.
- **Tauri-fit:** Inspiration for IPC payload validation: refinement-typed schema annotations on commands (e.g., "URL must match scheme allowlist") could be SMT-checked at build.
- **Maturity:** Mature research tool.
- **Home:** https://ucsd-progsys.github.io/liquidhaskell

### F*
- **Strong at:** Dependently-typed verification language; extracts to OCaml/F#/C/Rust.
- **Superpower:** Used to build **HACL\*** (verified crypto, in Firefox/Linux), **EverParse** (verified binary parsers), **miTLS**. Mixes SMT automation with manual proofs.
- **Tauri-fit:** Use F* / EverParse to generate the *binary IPC parser* from a schema with formal memory-safety guarantees. Critical surface for a security-sensitive framework.
- **Maturity:** Production-grade for the verified-software niche; steep curve.
- **Home:** https://www.fstar-lang.org

### Idris 2
- **Strong at:** Pure dependent types with quantitative type theory (linear/erased annotations).
- **Superpower:** Types-as-specs you actually write, with interactive editor support (case-split, expression search). QTT means linear types are first-class — capability used exactly once.
- **Tauri-fit:** Linear capability tokens: a permission token of type `1 FsRead` *must* be consumed exactly once.
- **Maturity:** Pre-1.0 in practice; stable for research.
- **Home:** https://www.idris-lang.org

### Lean 4
- **Strong at:** Dependent types + macro/metaprogramming powerful enough to be the implementation language for Lean itself.
- **Superpower:** Macro system + tactic framework lets you write DSLs the kernel can verify. Mathlib is the largest library of formalized math. Lean 4 also runs as a real general-purpose language.
- **Tauri-fit:** Verification side-channel: model IPC protocol in Lean, prove invariants, generate Rust. Or borrow Lean's macro engine ideas in a Rust proc-macro for a verified UI DSL.
- **Maturity:** Lean 4 stable; toolchain still evolving.
- **Home:** https://lean-lang.org

### ATS
- **Strong at:** Dependent + linear types in a systems language.
- **Superpower:** Statically tracks pointer aliasing, lifetimes, resource use. "Rust before Rust" with proof obligations.
- **Tauri-fit:** Mostly inspirational — borrow-checker-with-proofs for FFI safety boundaries.
- **Maturity:** Niche; small community.
- **Home:** http://www.ats-lang.org

---

## 4. TLA+ / formal modeling

### TLA+
- **Strong at:** Specifying concurrent/distributed system behavior in temporal logic; model-checked by TLC.
- **Superpower:** Found correctness bugs in DynamoDB, Cosmos DB, S3. "What states can my system be in?" — model checker brute-forces it.
- **Tauri-fit:** Specify the IPC protocol (command → ack → result, with timeouts/cancellation) in TLA+ and model-check before implementation. Especially valuable for window-lifecycle and plugin-loading state machines.
- **Maturity:** Industrial use at AWS, MS, MongoDB.
- **Home:** https://lamport.azurewebsites.net/tla/tla.html

### PlusCal
- **Strong at:** Pseudocode that compiles to TLA+ — lower barrier to entry.
- **Superpower:** Imperative syntax means engineers can write specs that read like pseudocode and still get model-checked.
- **Tauri-fit:** Same as TLA+, but the language to actually onboard developers with.
- **Maturity:** Mature, ships with TLA Toolbox.
- **Home:** https://lamport.azurewebsites.net/tla/pluscal.html

### Alloy
- **Strong at:** Relational logic + finite model finder; great for structural specs (schemas, permissions).
- **Superpower:** Visual instance generator — see counterexample structures graphically. Great for proving permission/role models can't be tricked.
- **Tauri-fit:** Specify the **plugin permission model** in Alloy (e.g., "no plugin can elevate to FS write without user consent"). Generate counterexamples.
- **Maturity:** Mature (MIT).
- **Home:** https://alloytools.org

### Quint
- **Strong at:** TLA+ semantics with modern syntax — Informal Systems' answer to TLA+'s syntactic friction.
- **Superpower:** Types! Records! Modules! Standard tooling (LSP, REPL, JSON traces). Inter-op with Apalache (symbolic checker, often faster than TLC).
- **Tauri-fit:** Drop-in replacement for TLA+ when you want devs to actually run model checks daily. Better story for protocol specs in CI.
- **Maturity:** v0.x stable, used by Cosmos chains.
- **Home:** https://quint-lang.org

### P (Microsoft)
- **Strong at:** State-machine-first language for asynchronous event-driven systems with built-in model checking.
- **Superpower:** *Programs you write are executable AND model-checkable*. Used to verify Azure Storage, USB drivers, robotics. Communicating state machines as the unit.
- **Tauri-fit:** **Excellent fit** — IPC handlers, window state, plugin lifecycle are all communicating state machines. Write them in P; ship the generated C/Rust; model-check the protocol in CI.
- **Maturity:** Production at Microsoft and Amazon (S3).
- **Home:** https://p-org.github.io/P

### ProB
- **Strong at:** Animator/model checker for B-method, Event-B, TLA+, Z, CSP.
- **Superpower:** Interactive animation of specifications — step through state space visually.
- **Tauri-fit:** Auxiliary verification + visual exploration for protocol specs.
- **Maturity:** Mature (rail-industry deployments).
- **Home:** https://prob.hhu.de

---

## 5. State-machine DSLs

### SCXML
- **Strong at:** W3C standard XML format for Harel statecharts.
- **Superpower:** Vendor-neutral interchange format with hierarchical/parallel states; many implementations (Apache Commons SCXML, Qt SCXML).
- **Tauri-fit:** Possible interchange format if the framework wants tooling-neutral state-machine specs.
- **Maturity:** Standardized; uneven library quality.
- **Home:** https://www.w3.org/TR/scxml

### XState (Stately)
- **Strong at:** JS/TS implementation of statecharts; visual editor + typed `setup`.
- **Superpower:** **Visual editor (Stately) round-trips with code.** v5 has end-to-end TS inference: events, guards, actions, context all typed. Inspector for time-travel debugging.
- **Tauri-fit:** Already JS-first — natural fit for the renderer side. Pattern for Rust side: a `statechart!` macro mirroring XState semantics. *Strongest UX-grade statechart tooling on the planet.*
- **Maturity:** v5 stable.
- **Home:** https://stately.ai/docs/xstate

### Harel statecharts (concept)
- **Strong at:** Original idea — hierarchy + orthogonality + history states.
- **Superpower:** Compresses combinatorial explosion of flat FSMs into composable hierarchies.
- **Tauri-fit:** Conceptual baseline for any state-machine DSL the framework adopts.
- **Maturity:** Concept since 1987.
- **Home:** https://en.wikipedia.org/wiki/State_diagram#Harel_statechart

---

## 6. UI declaration DSLs

### SwiftUI-style
- **Strong at:** Declarative views via result-builder DSL; binding via property wrappers.
- **Superpower:** `@State`, `@Binding`, `@Observable` make state plumbing zero-ceremony. Result builders compose views without runtime overhead.
- **Tauri-fit:** Inspiration for a Rust macro DSL: `#[view]` blocks with attribute-driven state. Pair with reactive primitives.
- **Maturity:** Mature (Apple).
- **Home:** https://developer.apple.com/xcode/swiftui

### Jetpack Compose / JetBrains Compose Multiplatform
- **Strong at:** Kotlin-DSL declarative UI; multiplatform via JB Compose.
- **Superpower:** Compiler plugin handles recomposition automatically — no virtual DOM, fine-grained skip. `remember {}` is the cleanest hook story going.
- **Tauri-fit:** JB Compose targets desktop *with* webview alternatives; DX baseline to beat. Compiler-plugin idea is transferable to Rust proc-macros.
- **Maturity:** Compose Android stable; CMP stable for desktop.
- **Home:** https://www.jetbrains.com/lp/compose-multiplatform

### Slint (.slint)
- **Strong at:** Declarative UI DSL for Rust/C++/JS desktop & embedded; native renderer (no webview).
- **Superpower:** **Designer-friendly DSL** that VSCode/Figma plugins can edit live; compiled to native, blazingly fast on embedded. Property bindings, state machines, animations all in `.slint`.
- **Tauri-fit:** *Direct competitor* — but the DSL design is a model for "declare components in a non-XML, non-JS DSL with hot reload." Could be a backend option for a webview-skeptical Tauri-alt.
- **Maturity:** v1.x stable; commercial product (formerly SixtyFPS).
- **Home:** https://slint.dev

### Iced
- **Strong at:** Pure Rust Elm-architecture GUI.
- **Superpower:** Strict TEA discipline — `Message` → `update` → `view` — gives unmatched testability and predictable state. No runtime, no JS.
- **Tauri-fit:** Excellent reference for a Rust-first UI option; Elm architecture is the cleanest pattern for IPC-heavy state.
- **Maturity:** Pre-1.0 but in production (System76 Cosmic DE).
- **Home:** https://iced.rs

### Dioxus (RSX)
- **Strong at:** React-like in Rust; targets web, desktop (webview), mobile, TUI.
- **Superpower:** RSX macro looks like JSX but is fully type-checked at compile time. Hot reload of RSX without recompiling Rust. **Closest existing analog to a "Tauri-like Rust framework."**
- **Tauri-fit:** Direct reference design. Steal: hot-reload-without-recompile, RSX ergonomics, signals-based reactivity.
- **Maturity:** v0.6+ active.
- **Home:** https://dioxuslabs.com

### Leptos (`view!`)
- **Strong at:** Fine-grained reactive Rust framework (web + SSR).
- **Superpower:** Signals (à la SolidJS) compile to surgical DOM updates — no virtual DOM diffing. `view!` macro is RSX-class ergonomics.
- **Tauri-fit:** Renderer-side option. Signal model is *the* state-management primitive to copy for the Rust side.
- **Maturity:** v0.7+ stable.
- **Home:** https://leptos.dev

### Sycamore
- **Strong at:** Solid-style reactive Rust framework; simpler/smaller than Leptos.
- **Superpower:** `view! {}` macro; reactive scopes; minimal runtime.
- **Tauri-fit:** Lighter alternative to Leptos for embedded webviews.
- **Maturity:** Stable but smaller community.
- **Home:** https://sycamore.dev

### Druid → Xilem (Linebender)
- **Strong at:** Data-oriented Rust UI; Xilem is the modern reactive successor.
- **Superpower:** Xilem's *view tree as plain Rust values* + clever diffing — cleanest reactive Rust UI proposal yet from Linebender.
- **Tauri-fit:** Architectural inspiration — "view trees are values, diffed cheaply" is gold for hot-reloading.
- **Maturity:** Druid maintenance; Xilem active development.
- **Home:** https://github.com/linebender/xilem

### Makepad Live DSL
- **Strong at:** Live-editable UI DSL for Rust, GPU-rendered, designer-mode and code-mode unified.
- **Superpower:** **Live-edit values from a running app** — change a color, watch it propagate. The DSL is parsed and applied at runtime without restart.
- **Tauri-fit:** Steal the *live-DSL* idea for theme/styles in a webview app — bypass full reload for design tweaks.
- **Maturity:** Pre-1.0; flashy demos.
- **Home:** https://makepad.nl

### QML (Qt)
- **Strong at:** Mature declarative UI markup with property bindings + JS for behavior.
- **Superpower:** 15+ years of designer-friendly markup; bindings are reactive by default. Best legacy in declarative-UI space.
- **Tauri-fit:** Reference for "what does a *mature* declarative UI DSL look like after decades of feedback." Lessons re: dynamic vs static typing in markup.
- **Maturity:** Very mature.
- **Home:** https://doc.qt.io/qt-6/qmlapplications.html

### Flutter Dart DX
- **Strong at:** Hot reload + tree-based widget DSL; multi-platform.
- **Superpower:** Sub-second hot reload was the bar everyone now chases. Strong tooling, excellent error messages.
- **Tauri-fit:** Hot-reload UX is the bar. Widget composition patterns are translatable.
- **Maturity:** Very mature.
- **Home:** https://flutter.dev

### Elm
- **Strong at:** The Elm architecture (TEA) — Model/Msg/update/view in one religion.
- **Superpower:** "No runtime exceptions in practice" — type system + immutable Model + pure functions. Compiler error messages set the industry standard.
- **Tauri-fit:** Architectural blueprint for IPC: messages flow in, immutable model updates, view re-renders. Plus aspirational compiler-error UX.
- **Maturity:** Stable but stagnant.
- **Home:** https://elm-lang.org

---

## 7. Styling DSLs

### Tailwind CSS
- **Strong at:** Utility-first CSS; class soup but disciplined.
- **Superpower:** Atomic CSS produces tiny bundles after JIT purge. Default constraints (spacing scale, color palette) prevent design drift. v4 uses Oxide engine — Rust-native.
- **Tauri-fit:** Default styling for the webview side; framework should ship preset config.
- **Maturity:** Industry-standard.
- **Home:** https://tailwindcss.com

### UnoCSS
- **Strong at:** Atomic CSS engine, customizable rules, fast.
- **Superpower:** **Author custom rule presets** — DSL for inventing your own utilities. Often 5-10× faster than Tailwind v3 (v4 closes the gap).
- **Tauri-fit:** Better engine if framework wants to ship its own design-system utilities.
- **Maturity:** Stable.
- **Home:** https://unocss.dev

### vanilla-extract
- **Strong at:** TS-typed CSS-in-JS that compiles to static `.css` at build.
- **Superpower:** *Zero runtime* — all styles resolved at build. TS types for tokens, recipes, sprinkles. No runtime stylesheet injection cost.
- **Tauri-fit:** Best-in-class for typed styling in a webview without runtime tax.
- **Maturity:** Stable.
- **Home:** https://vanilla-extract.style

### Stitches
- **Strong at:** CSS-in-JS with variants + tokens, near-zero runtime.
- **Superpower:** First-class `variants` + `compoundVariants` — design-system primitives baked in.
- **Tauri-fit:** Patterns to mimic in a typed Rust styling DSL.
- **Maturity:** Stable; project paused but spec is the reference design.
- **Home:** https://stitches.dev

### Lightning CSS / CSS Modules
- **Strong at:** Rust-based CSS transformer (Parcel) + scoped CSS via filename.
- **Superpower:** Lightning CSS in Rust — fast, supports targeted browser polyfilling. CSS Modules give scoping with no runtime.
- **Tauri-fit:** Best toolchain pairing for a Rust-native framework — Lightning CSS is already in Tauri's ecosystem space.
- **Maturity:** Stable.
- **Home:** https://lightningcss.dev

---

## 8. Configuration languages with great DX

### Dhall
- **Strong at:** Total functional config language — no I/O, terminating, hashable.
- **Superpower:** **Imports are URLs with hash-pinning** — supply-chain safe by construction. Total typing, no surprises. Output to JSON/YAML/Nix.
- **Tauri-fit:** Could be the framework's config language for plugin manifests (hash-pinned imports = trustworthy plugin metadata).
- **Maturity:** Stable but quiet community.
- **Home:** https://dhall-lang.org

### CUE
- **Strong at:** Lattice-based config (configuration *and* schema in one language).
- **Superpower:** Unification — a config and its schema are the same kind of value; merging is associative/commutative/idempotent. Catches Kubernetes-style "merge and pray" bugs.
- **Tauri-fit:** Killer for cross-environment app config (dev/staging/prod) and for plugin manifest validation.
- **Maturity:** Stable.
- **Home:** https://cuelang.org

### Nickel
- **Strong at:** Nix-inspired typed config language with contracts (gradual refinement).
- **Superpower:** **Contracts** — runtime predicates that act like refinement types: `name | String | NonEmpty`. Mergeable records like Nix without the obscurity.
- **Tauri-fit:** Plugin config that needs runtime validation with helpful error messages. Tweag pedigree.
- **Maturity:** v1.x; smaller adoption.
- **Home:** https://nickel-lang.org

### KCL
- **Strong at:** Cloud-native config language with static types + constraints.
- **Superpower:** Schemas with constraints (`min`, `max`, regex), Kubernetes-friendly, lockfile model. CNCF sandbox.
- **Tauri-fit:** If targeting cloud deploys + native bundles, KCL bridges both with one schema language.
- **Maturity:** v0.x; adoption growing.
- **Home:** https://kcl-lang.io

### Pkl (Apple)
- **Strong at:** Typed config with classes, modules, validation; codegen to Swift/Kotlin/Java/Go/...
- **Superpower:** **Codegen of typed bindings** for many languages from one source of truth. Strong types, defaulted fields, computed properties, amends/inheritance. Excellent IDE support.
- **Tauri-fit:** **Outstanding fit** — write app + plugin config schema once in Pkl, generate Rust/TS bindings, validate at load time. Maps perfectly to "framework config + plugin manifests."
- **Maturity:** Apple-backed, v0.25+; rapidly adopted.
- **Home:** https://pkl-lang.org

### Starlark
- **Strong at:** Bazel/Buck's deterministic Python subset.
- **Superpower:** Hermetic, no I/O, no recursion — guarantees fast/repeatable evaluation.
- **Tauri-fit:** If framework adopts Bazel/Buck-style hermetic build rules; otherwise overkill.
- **Maturity:** Very mature.
- **Home:** https://github.com/bazelbuild/starlark

---

## 9. Schema-first DX

### TypeScript + Zod
- **Strong at:** Runtime validation with full TS type inference.
- **Superpower:** `z.infer<typeof Schema>` — write the validator, get the type. One source of truth.
- **Tauri-fit:** Default validator for IPC payloads on the webview side. Pair with Rust `serde` + `schemars` for full-stack typing.
- **Maturity:** Industry-standard.
- **Home:** https://zod.dev

### Effect-Schema (Effect-TS)
- **Strong at:** Schema validation tightly integrated with the Effect runtime (TS effect system).
- **Superpower:** Schemas double as decoders/encoders/arbitraries; deep integration with structured concurrency, DI, retries. Effect is the closest TS gets to ZIO/Cats Effect.
- **Tauri-fit:** If renderer adopts Effect, schemas + IPC + retry/timeout/observability come for free.
- **Maturity:** v3.x stable.
- **Home:** https://effect.website

### ArkType
- **Strong at:** TS-native runtime types written *as TS expressions*.
- **Superpower:** ~100× faster validation than Zod (claimed); syntax is plain TS strings (`"string|number"`); types fully derived.
- **Tauri-fit:** Performance-sensitive IPC payload validators on the webview side.
- **Maturity:** v2 stable.
- **Home:** https://arktype.io

### Smithy
- **Strong at:** AWS's IDL for service APIs; codegen to many languages.
- **Superpower:** Trait system for cross-cutting concerns (auth, retries, pagination); generates servers/clients/SDKs.
- **Tauri-fit:** **Strong candidate** for the IPC schema layer — Smithy describes a "command service" once, generates TS + Rust + docs.
- **Maturity:** Production at AWS.
- **Home:** https://smithy.io

### TypeSpec (Microsoft)
- **Strong at:** Microsoft's API description language; OpenAPI/JSON-Schema/Protobuf codegen.
- **Superpower:** Concise, TypeScript-flavored syntax; designed *as a schema-authoring DX win*. Multi-target codegen.
- **Tauri-fit:** Alternative to Smithy; arguably nicer authoring UX.
- **Maturity:** v0.x → 1.x; growing fast.
- **Home:** https://typespec.io

---

## 10. Testing DSLs

### Gherkin / Cucumber
- **Strong at:** Given/When/Then BDD scenarios in plain English.
- **Superpower:** Non-developers can read and (sometimes) write specs.
- **Tauri-fit:** End-to-end scenarios for the framework's own integration tests; possibly UAT for app developers.
- **Maturity:** Mature.
- **Home:** https://cucumber.io

### QuickCheck / Hedgehog (Haskell-family)
- **Strong at:** Property-based testing — assert universal laws, library generates inputs.
- **Superpower:** **Shrinking** finds the minimal failing input. Hedgehog has integrated shrinking.
- **Tauri-fit:** Should be the *default* test style for IPC roundtrip and serializer correctness.
- **Maturity:** Mature.
- **Home:** https://hackage.haskell.org/package/QuickCheck

### Hypothesis (Python)
- **Strong at:** PBT for Python with magical strategies.
- **Superpower:** *Stateful testing* (`RuleBasedStateMachine`), *targeted PBT*. Best PBT UX in any language.
- **Tauri-fit:** Reference for ergonomic strategies API; copy stateful-test idea for testing window/plugin lifecycles.
- **Maturity:** Mature.
- **Home:** https://hypothesis.works

### fast-check (TS/JS)
- **Strong at:** PBT for the JS world.
- **Superpower:** Arbitraries compose like Hypothesis; integrates with Jest/Vitest.
- **Tauri-fit:** Default PBT lib for the webview test suite.
- **Maturity:** Stable.
- **Home:** https://fast-check.dev

### proptest / quickcheck (Rust)
- **Strong at:** PBT for Rust; proptest has integrated shrinking via persistence.
- **Superpower:** `proptest!` macro + regression files → flaky tests become reproducible.
- **Tauri-fit:** Default PBT for the Rust core.
- **Maturity:** Stable.
- **Home:** https://github.com/proptest-rs/proptest

### Jepsen + Elle
- **Strong at:** Distributed-systems consistency testing; Elle checks transaction histories against consistency models.
- **Superpower:** Elle reads operation histories and outputs *which* consistency level was violated, with witness cycles.
- **Tauri-fit:** Probably overkill for desktop; valuable if framework offers sync/replication.
- **Maturity:** Mature.
- **Home:** https://github.com/jepsen-io/elle

---

## 11. Build / release DX

### Nix
- **Strong at:** Hermetic, reproducible builds; everything-as-derivations.
- **Superpower:** *Bit-for-bit reproducible* builds; `flake.nix` pins every dep. Solves "works on my machine" forever.
- **Tauri-fit:** Should be the **recommended** build/release path — reproducible app bundles, hermetic CI.
- **Maturity:** Mature; flakes stable.
- **Home:** https://nixos.org

### Bazel
- **Strong at:** Polyglot build system; remote caching; correctness via hermeticity.
- **Superpower:** Massive monorepo perf; remote build execution.
- **Tauri-fit:** Probably overkill for typical app teams; valuable for the framework's own monorepo.
- **Maturity:** Industry-standard.
- **Home:** https://bazel.build

### Just (justfiles)
- **Strong at:** Make-replacement task runner with sane syntax.
- **Superpower:** No `.PHONY` dance; cross-platform; recipe parameters; `set shell := [...]`. Tiny binary.
- **Tauri-fit:** Default task runner shipped with the framework's project template.
- **Maturity:** Stable; widely adopted.
- **Home:** https://github.com/casey/just

### Mise (formerly rtx) / asdf
- **Strong at:** Polyglot version manager — Node, Rust, Python, Java, etc. from one config.
- **Superpower:** `.tool-versions` / `mise.toml` pins toolchains per project. Mise is a Rust rewrite, much faster than asdf.
- **Tauri-fit:** Recommended onboarding tool; `mise.toml` in project template.
- **Maturity:** Mise stable; asdf mature.
- **Home:** https://mise.jdx.dev

### Earthly
- **Strong at:** Containerized, repeatable builds with Makefile-ish syntax.
- **Superpower:** Builds run identically locally and in CI; caches per target like Bazel but easier.
- **Tauri-fit:** Good middle ground for CI builds when full Nix is too much.
- **Maturity:** Stable.
- **Home:** https://earthly.dev

### Dagger
- **Strong at:** Programmable CI/CD pipelines as code (TS/Go/Python SDKs over a container engine).
- **Superpower:** **Pipelines are real programs** with types, tests, reuse. Same pipeline runs locally and on any CI provider.
- **Tauri-fit:** Excellent for the framework's release pipeline — sign, notarize, publish across platforms in typed code.
- **Maturity:** v0.x → 1.x.
- **Home:** https://dagger.io

### cargo-dist / cargo-release / release-plz
- **Strong at:** Rust-native release automation.
- **Superpower:** cargo-dist generates installers/CI for many platforms from a `Cargo.toml` block. release-plz auto-PRs version bumps + changelogs.
- **Tauri-fit:** Should ship out-of-the-box for framework users.
- **Maturity:** Stable.
- **Home:** https://github.com/axodotdev/cargo-dist

---

## 12. Documentation DSLs

### MDX
- **Strong at:** Markdown + JSX — embed live React components in docs.
- **Superpower:** Component-first docs; interactive examples are first-class. Used by Docusaurus, Astro Starlight, Nextra.
- **Tauri-fit:** Default docs format; ship a starter Starlight/Nextra site.
- **Maturity:** Stable.
- **Home:** https://mdxjs.com

### Typst
- **Strong at:** Markup-based typesetting; LaTeX killer with sane syntax + ~0.1 s incremental render.
- **Superpower:** **Real programming language** (typed!) for content. Compiles fast. Errors are sane. Designed for typesetting; excellent for technical docs/PDF/specs.
- **Tauri-fit:** Generate framework reference manuals/spec PDFs from Typst sources. *Significantly* better DX than LaTeX for any doc that becomes a PDF.
- **Maturity:** v0.13+; production-grade.
- **Home:** https://typst.app

### Quarto
- **Strong at:** Pandoc + computational docs (R/Python/Julia) with versatile output.
- **Superpower:** One source → HTML, PDF, Word, slides, books, websites. Code chunks executed.
- **Tauri-fit:** Better for data-heavy docs (perf reports, benchmarks); less so for app-dev guides.
- **Maturity:** Stable (Posit).
- **Home:** https://quarto.org

### Antora
- **Strong at:** Multi-repo, versioned AsciiDoc documentation site builder.
- **Superpower:** Pulls docs from many repos, single site, full version matrix.
- **Tauri-fit:** Good if framework docs span multiple repos (core, plugins, examples).
- **Maturity:** Stable.
- **Home:** https://antora.org

### Asciidoc(tor)
- **Strong at:** Markdown-evolved markup with proper semantic features (admonitions, includes, attributes).
- **Superpower:** First-class `include::` and conditionals — composable docs that scale beyond a flat MD pile.
- **Tauri-fit:** Better than MD for the framework's *reference* docs.
- **Maturity:** Mature.
- **Home:** https://asciidoctor.org

---

## 13. Observability DSLs

### PromQL
- **Strong at:** Query language for Prometheus time-series.
- **Superpower:** Range vectors, label matchers, recording rules — *the* metrics query DSL.
- **Tauri-fit:** Frame the framework's metrics emission against Prom-friendly conventions.
- **Maturity:** Industry-standard.
- **Home:** https://prometheus.io/docs/prometheus/latest/querying/basics

### LogQL
- **Strong at:** Loki's PromQL-shaped log query DSL.
- **Superpower:** Same mental model as PromQL but for logs; cheap log storage + label-based indexing.
- **Tauri-fit:** Pair with Prom for the recommended observability stack.
- **Maturity:** Stable.
- **Home:** https://grafana.com/docs/loki/latest/query

### OpenTelemetry semantic conventions
- **Strong at:** Standardized attribute names for traces/metrics/logs.
- **Superpower:** Cross-vendor portability; if you emit `http.request.method` everywhere, every backend understands it.
- **Tauri-fit:** **Mandatory** baseline — emit traces using OTel semantic conventions for IPC commands, plugin lifecycle, window ops.
- **Maturity:** v1.x conventions stable.
- **Home:** https://opentelemetry.io/docs/specs/semconv

### Rust `tracing` macros
- **Strong at:** Structured, span-based logging/tracing for Rust.
- **Superpower:** `#[instrument]` adds zero-boilerplate spans. Subscribers do the dispatch — JSON, OTel, console, fmt — all swappable.
- **Tauri-fit:** **Default observability layer** for the framework's Rust core. Already in Tauri's neighborhood.
- **Maturity:** Stable.
- **Home:** https://docs.rs/tracing

---

## 14. Plugin / extension scripting languages

### Lua + sol2 (and `mlua` for Rust)
- **Strong at:** Tiny, fast scripting; sol2 is the C++ embedding library that nails ergonomics.
- **Superpower:** sol2 maps C++ types/methods to Lua with template magic; Lua itself fits in 200 KB. `mlua` ports this DX to Rust.
- **Tauri-fit:** Lua via `mlua` is the gold standard for Rust plugin scripting; trivial sandboxing.
- **Maturity:** Lua mature; mlua stable.
- **Home:** https://www.lua.org

### Fennel
- **Strong at:** Lispy syntax that compiles to Lua.
- **Superpower:** Macros + immutability + Clojure-ish syntax with Lua's tiny runtime. Zero-cost compile-down.
- **Tauri-fit:** Optional Lisp frontend over Lua plugin runtime.
- **Maturity:** Stable.
- **Home:** https://fennel-lang.org

### Janet
- **Strong at:** Embeddable Lisp, single-file C, PEG grammars + threads built in.
- **Superpower:** First-class PEG (parsing expression grammars) means plugins can ship parsers ergonomically. Fibers + supervisors built in.
- **Tauri-fit:** Better-batteries-included alternative to Lua for embedding (via FFI).
- **Maturity:** Stable.
- **Home:** https://janet-lang.org

### Wren
- **Strong at:** Small embeddable class-based language; OO + fibers.
- **Superpower:** Designed *expressly* for embedding; fast, simple C API; clean OO without surprises.
- **Tauri-fit:** Plugin scripting if Lua's prototype model feels foreign.
- **Maturity:** Stable.
- **Home:** https://wren.io

### Rhai
- **Strong at:** Embedded scripting in pure Rust.
- **Superpower:** **Pure Rust** — no FFI, no unsafe, sandboxing knobs (max ops, max stack, function whitelists). Trivial to expose Rust types/functions.
- **Tauri-fit:** **Strongest candidate** for plugin scripting in a Rust framework — same language as host, no FFI surface, native sandboxing.
- **Maturity:** Stable.
- **Home:** https://rhai.rs

### Steel (Scheme in Rust)
- **Strong at:** Embedded Scheme interpreter for Rust hosts.
- **Superpower:** Macros, continuations, contracts — full Scheme power in Rust. Used by Helix editor.
- **Tauri-fit:** If plugin authors want Lisp/macro power; otherwise Rhai is simpler.
- **Maturity:** Pre-1.0 but used by Helix.
- **Home:** https://github.com/mattwparas/steel

### Gluon
- **Strong at:** Statically-typed embeddable functional language for Rust.
- **Superpower:** Hindley-Milner types in a scripting language — plugins type-check before they run.
- **Tauri-fit:** If you want the *type-safety story* on the plugin side too. Niche but compelling.
- **Maturity:** Pre-1.0; small community.
- **Home:** https://gluon-lang.org

### Wasm Component Model (WIT / WASI Preview 2)
- **Strong at:** Polyglot, sandboxed, capability-controlled extension runtime.
- **Superpower:** **WIT + Component Model** — typed, language-neutral interfaces, capability-based imports. Plugins in Rust/Go/JS/Python against one ABI.
- **Tauri-fit:** **Probably the right answer** for a 2026-era plugin model — strongest sandboxing + polyglot. Pair with WAC for composition.
- **Maturity:** Component Model recently stabilized; wasmtime production-grade.
- **Home:** https://component-model.bytecodealliance.org

### Extism
- **Strong at:** "Plugins for everything" — embeds wasm plugins with simple host SDKs in many languages.
- **Superpower:** Lower friction than raw component-model; great DX for plugin authors.
- **Tauri-fit:** Pragmatic shortcut to a wasm plugin system if Component Model is too raw.
- **Maturity:** Stable.
- **Home:** https://extism.org

---

## 15. Markup / content DSLs

### Pollen
- **Strong at:** Racket-based publishing system for "book-like" projects.
- **Superpower:** Tag functions are real Racket — content + computation unified. "Practical Typography" was built with it.
- **Tauri-fit:** Niche; relevant if framework targets long-form authoring apps.
- **Maturity:** Stable, niche.
- **Home:** https://pollenpub.com

### Djot
- **Strong at:** John MacFarlane's (CommonMark author) successor markup — cleaner than Markdown, simpler than Asciidoc.
- **Superpower:** Unambiguous parsing rules; first-class attributes (`{.class}`) and spans.
- **Tauri-fit:** Strong "lighter Asciidoc, better Markdown" candidate for any user-content markup.
- **Maturity:** Spec stable; small ecosystem.
- **Home:** https://djot.net

---

## Cross-cutting takeaways for synthesis

1. **IPC schema layer** — Pkl or Smithy/TypeSpec for one-source typed bindings (Rust + TS). Validate with refinement-style constraints inspired by Liquid Haskell / Nickel contracts.
2. **State machines as IPC handlers** — P-language or XState-style DSL with a Rust `statechart!` macro; spec-check critical protocols in TLA+/Quint in CI.
3. **Plugin model** — Wasm Component Model (capability-typed, polyglot) as primary; Rhai as in-process scripting alternative for fast, zero-FFI use cases. Steal Unison's content-addressed identity for plugin distribution.
4. **UI DSL** — Either webview-based (Dioxus RSX / Leptos signals) or native (Slint / Iced / Xilem) as alternative renderers. Hot-reload of UI without recompile is the bar (Flutter / Makepad).
5. **Effect typing on commands** — Koka-style row-effect annotations as inspiration; concretely a proc-macro that records `#[command(effects(fs.read, dialog.open))]` and the framework enforces a capability check.
6. **Config language** — Pkl (or CUE) for app/plugin config with codegen to Rust + TS.
7. **Observability** — Rust `tracing` + OTel semantic conventions out of the box.
8. **Build/release** — Nix flake template + cargo-dist + Just; Mise for toolchain pinning.
9. **Docs** — MDX (Starlight/Nextra) for guides; Typst for reference PDFs.
10. **Test DSL defaults** — proptest + fast-check for PBT; Quint/TLA+ for the protocol spec; Cucumber-ish for cross-platform smoke tests.
