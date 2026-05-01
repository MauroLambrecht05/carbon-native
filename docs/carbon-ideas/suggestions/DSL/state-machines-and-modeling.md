# State Machines and Formal Modeling

> Window lifecycle, plugin loading, IPC handshake, sync conflict resolution — every nontrivial part of a Tauri-like framework is a communicating state machine, and the bugs that ship are almost always missing transitions or unanticipated interleavings. The fix is not "more tests" — it's writing the state machine *as* the spec, in a DSL the model checker can analyze, and either generating the implementation or proving it matches.

## TLA+
**What it is:** Specification language in temporal logic, model-checked by TLC.
**Superpower:** Found correctness bugs in DynamoDB, Cosmos DB, S3 *before* they shipped. Brute-forces the reachable state space and reports counterexample traces.
**Where it plugs in:** Specifying critical protocols (IPC handshake, plugin lifecycle, window state) before implementation. Rerun in CI.
**Maturity:** Industrial use at AWS, Microsoft, MongoDB.
**Home:** https://lamport.azurewebsites.net/tla/tla.html

## PlusCal
**What it is:** Pseudocode-flavored syntax that compiles to TLA+.
**Superpower:** Imperative form means engineers can write specs that read like code and still get model-checked.
**Where it plugs in:** Onboarding ramp for TLA+ — write protocol specs in PlusCal, let TLC explore.
**Maturity:** Mature, ships with TLA Toolbox.
**Home:** https://lamport.azurewebsites.net/tla/pluscal.html

## Quint
**What it is:** TLA+ semantics with modern syntax (Informal Systems).
**Superpower:** Real types, records, modules, LSP, REPL, JSON traces; Apalache symbolic checker is often faster than TLC.
**Where it plugs in:** The TLA+ replacement when you want devs to actually run model checks daily. Better story for CI.
**Maturity:** v0.x stable; used by Cosmos chains.
**Home:** https://quint-lang.org

## P (Microsoft)
**What it is:** State-machine-first language for asynchronous event-driven systems with built-in model checking.
**Superpower:** *Programs are executable AND model-checkable*. Used to verify Azure Storage, USB drivers, Amazon S3 ShardStore.
**Where it plugs in:** IPC handlers, window lifecycle, plugin loading — write them in P, generate C/Rust, model-check the protocol in CI.
**Maturity:** Production at Microsoft and Amazon.
**Home:** https://p-org.github.io/P

## Alloy
**What it is:** Relational logic + finite model finder for structural specs.
**Superpower:** Visual instance generator — see counterexample structures graphically. Strong for permission/role models.
**Where it plugs in:** Specify the plugin permission model in Alloy ("no plugin can elevate to FS write without user consent") and generate counterexamples.
**Maturity:** Mature (MIT).
**Home:** https://alloytools.org

## ProB
**What it is:** Animator/model checker for B-method, Event-B, TLA+, Z, CSP.
**Superpower:** Interactive animation of specs — step through state space visually.
**Where it plugs in:** Auxiliary verification when stakeholders need to *see* the protocol behave.
**Maturity:** Mature (rail-industry deployments).
**Home:** https://prob.hhu.de

## XState (Stately)
**What it is:** JS/TS implementation of statecharts; visual editor + typed `setup`.
**Superpower:** Visual editor (Stately) round-trips with code; v5 has end-to-end TS inference. The strongest UX-grade statechart tooling on the planet.
**Where it plugs in:** Renderer-side state machines (modal flows, wizard UIs, IPC client state). Pattern to mimic on the Rust side via a `statechart!` macro.
**Maturity:** v5 stable.
**Home:** https://stately.ai/docs/xstate

## SCXML
**What it is:** W3C XML format for Harel statecharts.
**Superpower:** Vendor-neutral interchange; many implementations (Apache Commons SCXML, Qt SCXML).
**Where it plugs in:** Skip unless you need tooling-neutral interchange; XML weight rarely earns its keep.
**Maturity:** Standardized; uneven library quality.
**Home:** https://www.w3.org/TR/scxml

## Harel statecharts (concept)
**What it is:** The 1987 idea — hierarchy + orthogonality + history states.
**Superpower:** Compresses combinatorial explosion of flat FSMs into composable hierarchies.
**Where it plugs in:** Conceptual baseline for any state-machine DSL — XState, SCXML, and modern variants all derive from it.
**Maturity:** Concept since 1987.
**Home:** https://en.wikipedia.org/wiki/State_diagram#Harel_statechart

## Recommendation for this framework

**Two complementary picks: P for protocol specs, XState for UI state.** They live at different layers and trying to use one for both is a category error.

**P is the unsung hero for IPC protocols.** Microsoft and Amazon use it to verify code that absolutely cannot have transition bugs (Azure Storage, S3 ShardStore). The killer property is that the program is both *executable* and *model-checkable* — you write the IPC handshake once in P, run it through the checker in CI to prove invariants ("no message is ever delivered out of order"), and ship the generated C/Rust. This dramatically beats writing the protocol in Rust and *also* writing a TLA+ spec — the latter always drifts.

**Quint over TLA+ for new specs.** TLA+ has the better track record but Quint's syntax is what makes the difference between "we have one spec the senior engineer wrote in 2024" and "every protocol change ships with a spec update." Modern types + LSP + JSON traces remove the friction. Apalache's symbolic checker often beats TLC on real-world specs. PlusCal is the historical onboarding ramp; it's now superseded.

**XState defines the renderer state surface.** Modal flows, multi-step wizards, IPC client states — all benefit from statechart compression of "ten boolean flags" into one hierarchical state. The visual editor (Stately) round-trips with code, which means designers can read and edit the same artifact engineers ship. Mirror this on the Rust side with a `statechart!` macro inspired by XState semantics; don't try to embed XState itself.

**Alloy is the niche specialist.** Use it once, when you formalize the plugin permission model — "is there any sequence of grants that lets a plugin elevate to FS write without user consent?" — and bottle the result in CI as a regression check. Don't try to use Alloy for general protocol verification; that's TLA+/Quint/P territory.

Skip SCXML (XML overhead, no codegen path that matters), and treat ProB as a presentation tool for stakeholder reviews rather than a daily driver.
