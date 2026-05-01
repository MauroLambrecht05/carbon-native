# Choice: how much formal verification do we invest in?

This is the question of how rigorous the security story has to be — at the level of "we proved the capability check is correct" rather than "we tested it on a thousand inputs and it never failed." Formal verification is the ladder that goes from empirical security ("we tried hard") to mathematical security ("we proved no input can cause the property to fail"). The rungs are well-known. The cost increases by orders of magnitude per rung. The benefit increases too, but not linearly, and not in proportion to the cost.

The temptation, for a project that has chosen to make security a load-bearing differentiator (Bet 4 in `00-the-frame/the-five-load-bearing-bets.md`), is to climb high on the ladder and announce the result. seL4 climbed all the way; CompCert climbed all the way; HACL\* climbed all the way for a specific narrow surface. Each of those projects is a multi-decade effort by teams of researchers with funding from defense or research agencies. Carbon-native is a desktop framework with a small team and a v1 ship target measured in months, not decades. The honest question is: which rungs of this ladder are worth climbing for us, given who we are?

This document lays out three positions — nothing, something specific, everything — explains what each one buys, what each one costs, what comparable projects have actually done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into `capability-codegen.md` (where the cap-state-machine logic lives), `permission-lockfile.md` (where the codegen's correctness matters), and into the supply-chain checks where verified parsers are an option.

## Where verification could apply, in principle

Before evaluating positions, get clear on what we'd verify if we verified anything. The candidates inside carbon-native:

**The capability state machine.** The rules governing the per-realm capability table — how a capability is granted, how a scope is narrowed, what happens on plugin load and plugin unload, how delegation between plugins works, whether a revocation propagates to derived authorities. This is a state machine, in the formal-methods sense: a finite set of states and transitions with safety properties ("a realm cannot perform an op without a handle that authorises it"; "an attenuated handle never authorises more than its parent"; "revocation removes all derived handles"). It is the *natural target* for TLA+ or Alloy specification; it is small enough to specify in a few hundred lines, and the properties are exactly the things a security review would ask about anyway.

**The IPC parser.** The MessagePack-shaped envelope decoder that parses every cross-process IPC frame (and, in the in-process case, every Invoke message between the host and a plugin). Parser bugs are a CVE source — a permissive decoder accepting inputs the strict decoder rejects, a length-prefix-overflow allowing a buffer over-read, an integer-coercion ambiguity letting an attacker forge a frame. Formal verification of parsers is a mature subfield (Project Everest's EverParse generates C parsers from a 3D format spec, with proofs of canonicality and memory safety; it's deployed in QUIC parsing for Microsoft Azure).

**The crypto primitives.** Ed25519 verification, ChaCha20-Poly1305, X25519 key exchange, BLAKE3 / SHA-256 hashing. These already exist as verified implementations: HACL\* (the Project Everest verified crypto library, used in Mozilla Firefox NSS and the Linux kernel's WireGuard module) and fiat-crypto (the verified bignum arithmetic used inside BoringSSL and Firefox). We don't write our own crypto; the question is whether we use a verified library (`aws-lc-rs` is FIPS-validated but not end-to-end verified; `ring` is well-audited but not verified; `hacl-star` Rust bindings are end-to-end verified but less mature). Picking one is a small choice; verification doesn't really enter as a separable activity.

**The update verifier.** The TUF-style metadata verifier (when/if we adopt TUF), the Sigstore signature-and-Rekor-inclusion verifier (when/if we adopt Sigstore). Both have prior verification work — TUF metadata semantics have been formalized in F\* and Coq, Sigstore primitives have well-studied proofs. Adoption-side, we'd use vetted libraries rather than verifying our own, so this is again a library-selection decision rather than an engineering project.

**The plugin loader's section parser.** The thing that walks a plugin DLL's section table to find `.carbon_sig`, parses the section's contents, and recomputes the loadable-segments digest. This is a parser of attacker-controlled input (a hostile plugin file fed to the runtime), and parser bugs here would let an attacker bypass Layer 1 verification. Smaller scope than IPC, similar verification techniques apply.

**The bytecode verifier.** Not currently a thing in carbon-native — we ship signed bytecode produced by `qjsc`, never load bytecode from untrusted sources, and the bytecode's integrity is downstream of the plugin signature chain. If carbon-native ever loads bytecode from untrusted sources (a v2+ "snap"-style extension model), the verifier becomes a security boundary and joins the list. v1 doesn't have it.

These are the candidates. The question is which to verify and how rigorously, given the cost.

## What carbon-native has today

Nothing formal. We have `cargo test` (unit tests), `proptest` for some property-based testing of capability scope canonicalisation, and a fuzzing harness sketched out for the IPC parser (cargo-fuzz, not yet running in CI). The capability core is being designed against `capability-codegen.md`'s prose specification, with the runtime invariants documented in comments and asserted with `debug_assert!`. The IPC parser is hand-written, with tests, but no formal model. The crypto is `ed25519-dalek` and `ring` (the latter intended to migrate to `aws-lc-rs` once the FIPS-validated path is needed by an enterprise customer).

This is the empirical-security baseline, and it's where every comparable project starts. Tauri ships at this level. Electron ships at this level. Slint ships at this level. Flutter desktop ships at this level. None of them has formally verified anything in their security-critical core. The question is whether we should, and where.

## Position A: nothing — empirical security only

Stay with the current testing stack. `cargo clippy` for lints, `cargo test` for unit tests, `proptest` for property-based testing of canonicalisation routines and capability lookup, `cargo-fuzz` for the IPC parser running on every PR with a 5-minute budget plus nightly long runs. No TLA+. No Verus. No Kani. No EverParse. The crypto is `aws-lc-rs` (FIPS-validated, audited, not formally verified end-to-end).

**What it buys:**
- Zero added engineering cost beyond what we're already doing.
- Zero added operational cost (no extra CI infrastructure, no specialist hire).
- Empirical security at the level Tauri/Electron/Slint achieve, which is "good enough that no high-severity CVE has shipped from their core in years."
- Property-based testing finds the same bugs formal verification would find, in practice, on the kinds of properties carbon-native cares about. `proptest` running 10,000 cases per CI run plus 1M cases nightly catches everything except the rarest edge cases. cargo-fuzz on the IPC parser, with corpus-evolution and crash minimization, catches parser-differential bugs of the kind that have hit real deployed systems.
- The team can ship v1 in months, not years.
- We can always climb the ladder later if the threat model changes (if carbon-native lands a contract with an aerospace customer, if a Snap-style untrusted-extension model gets added, etc.).

**What it costs:**
- We cannot claim "verified" anywhere in our marketing. The capability story is "we tested it thoroughly," not "we proved it correct." Some prospective users — government, defense, healthcare with HIPAA exposure, financial regulation — will rule us out on this alone.
- A subtle bug in the capability core can ship and not be found by tests. The class of bugs property-based testing misses (and formal verification would catch) is real but rare: it's typically a violation of a global invariant under a specific interleaving of operations that the property generator doesn't sample, e.g., "revocation during in-flight delegation." `proptest` is unlikely to find this; TLA+ would surface it in the model-checking pass.
- A parser-differential bug in the IPC layer can ship. cargo-fuzz finds the obvious ones (crash-bugs, panics, unhandled cases) but not the subtle "two encoders produce different bytes for the same logical value" or "the strict decoder accepts an input the canonical encoder couldn't have produced" kind. EverParse's generated parsers are constructed to make these structurally impossible.
- The "security-first framework" claim has a soft underbelly. Anyone who reads carbon-native's source carefully and asks "where's the proof that the cap check is correct?" gets the answer "we tested it." That's a fine answer for most purposes; it's not the best answer.

**What comparable projects do:**

- **Tauri**: this. Empirical testing only. No formal verification of the capability core, no TLA+ spec, no verified parser.
- **Electron**: this. (Plus a much larger surface from the embedded Chromium, where Google does some formal work on V8 isolates that incidentally protects Electron, but that's not Electron's own engineering.)
- **VS Code**: this.
- **Slint**: this.
- **Flutter**: this on the framework side; Skia has had some formal-methods work but it's not load-bearing.

**The benchmark for "we can do it well at this level":** Microsoft's TLA+ adoption for AWS S3-grade systems is *not* this; that's Position B. Most production software in the world ships at Position A and most of it is fine. Position A is the median, and the median is defensible.

**Effort:** zero added beyond current plan.

## Position B: TLA+ specification of the capability state machine, nothing else

Specify the capability state machine in TLA+. Machine-check the four safety properties: a realm cannot perform an op without a handle that authorises it; a handle granted to realm A cannot be used by realm B; attenuation strictly narrows; revocation removes all derived handles. Run TLC (the TLA+ model checker) or Apalache (the faster finite-state checker) on the spec, with bounded state-space exploration over realistic configurations (3 realms, 5 capabilities, 3 plugins, depth-3 delegation chains).

The TLA+ model is *not* an implementation proof. It does not prove that the Rust code matches the spec. It does prove that the spec itself is consistent and that the safety properties hold in the abstract model. The Rust implementation is then guided by the spec; reviewers ask "does this code conform to the spec," and the spec is the source of truth for what "correct" means.

**What it buys:**
- The capability state machine is specified in machine-checkable form. The four safety properties are proven to hold in the abstract model. The spec lights up edge cases that hand-reasoning misses — historically, TLA+ at AWS found bugs in the S3 metadata operations that decades of code review and testing had missed (the Amazon-internal "Use of Formal Methods at Amazon Web Services" paper, 2014, documents seven distinct bugs in production systems that TLA+ surfaced before they shipped).
- The spec becomes the API design's source of truth. When a developer asks "what should happen if a plugin is unloaded while one of its handles is in flight?" the spec has an answer; the implementation conforms. This is the design-aid value, separate from the verification value.
- The marketing claim moves from "we tested it" to "the capability state machine is specified in TLA+ and the safety properties are machine-checked." This is the same level Microsoft Azure, AWS S3, Cosmos DB, MongoDB, and Confluent Kafka publicly claim. Carbon-native isn't claiming seL4-grade correctness; we're claiming AWS-S3-grade correctness, which is well-established as a credible bar.
- The TLA+ work surfaces design questions early. The act of specifying forces precision on questions like "is delegation a primitive or derived from grant + scope?", "how does revocation interact with delegation depth?", "can a capability's scope widen, or only narrow?" These are questions the prose spec hand-waves; the TLA+ pass forces explicit answers.
- The cost is finite and known: ~2 person-weeks of a senior engineer's time for the initial spec, plus ~1 week for ongoing maintenance per minor release that touches the cap surface. Not a multi-year commitment.

**What it costs:**
- The 2 person-weeks have to come from somewhere; they're 2 weeks not spent on the codegen, the lockfile, the runtime check. Opportunity cost is real.
- The spec and the implementation can drift. The spec is green and the bug is in the code that implements the spec. Mitigations exist (refinement proofs via Apalache, code-review discipline, integration tests that exercise the corner cases the spec exposed) but none are free. The risk of "spec is green, code is buggy, we trust the spec, the bug ships" is non-zero.
- TLA+ is a specialty skill. Onboarding a new engineer to maintain the spec requires either prior exposure or a 2–3 week ramp on Lamport's textbook and the TLA+ toolbox. Not impossible — the AWS team trained dozens of engineers — but a real friction.
- TLC's state-space exploration scales badly. A spec with 3 realms × 5 capabilities × 3 plugins is small but already takes minutes to check; a spec with 10 realms × 20 capabilities × 10 plugins won't terminate. The spec has to be parametric in ways that keep the state space tractable, which is its own design challenge.
- The marketing claim is real but bounded. "We've TLA+-spec'd the cap state machine" is impressive to people who know what TLA+ is. To people who don't, it's just words. The audience that values it (security-conscious enterprise procurement, government, regulators) is real but small; the audience that doesn't notice (most JS developers) is most of our user base.

**What comparable projects do:**

- **Microsoft Azure** uses TLA+ for the core algorithms in Cosmos DB, the COSMOS storage system, and parts of the Service Bus. The use is documented in academic papers and in conference talks; the specs are not all public, but the practice is.
- **Amazon Web Services** uses TLA+ for S3, DynamoDB, EBS, and other foundational services. Chris Newcombe's 2014 paper "Use of Formal Methods at Amazon Web Services" is the canonical reference. AWS found seven distinct bugs in production systems through TLA+ that prior engineering had missed.
- **MongoDB** specifies the replication protocol in TLA+. Public.
- **Confluent** uses TLA+ for Kafka's transaction semantics.
- **CockroachDB** uses TLA+ for the distributed-consensus layer.

**The pattern:** TLA+ has reached "credibly used at large-scale production systems where correctness matters" status. It's not exotic anymore; it's a known investment for systems above some threshold of complexity and asset value. Carbon-native is on the small end of that threshold but plausibly on the right side: the capability state machine is the kind of thing TLA+ catches bugs in.

- **None** of the desktop frameworks we compete with (Tauri, Electron, Slint, Flutter, Qt) has a TLA+ spec of anything. Adopting TLA+ for the cap state machine would put us alone in the desktop-framework space. That's a marketing differentiator if we want to use it as one.

**Effort:** ~2 person-weeks initial, ~1 person-week per minor release ongoing. Total over 2 years of v1 maintenance: roughly 6–8 person-weeks. A bounded commitment.

## Position C: full verification — Verus / Kani / EverParse-generated implementation proofs

Specify the cap state machine in TLA+ (as Position B). Then go further: port the Rust capability-check implementation to Verus (SMT-backed verification of Rust functions, integrates with cargo) and *prove* that the implementation refines the TLA+ spec. Generate the IPC parser from EverParse (Project Everest's verified parser generator, produces C/Rust with proofs of canonicalisation and memory safety). Migrate crypto from `aws-lc-rs` to HACL\* (end-to-end verified). Use Kani (Amazon's bounded model checker for Rust, CBMC-backed) on the FFI shim crate that handles plugin loading. Use `cargo-careful` and Miri on every CI run.

This is Position B plus implementation-level proofs plus verified crypto plus verified parsers plus runtime-check exhaustive analysis.

**What it buys:**
- The strongest possible correctness claim short of seL4-grade end-to-end verification. The capability check is proven (in Verus) to refine the TLA+ spec. The IPC parser is provably canonical (no parser-differential possible by construction). The crypto is verified end-to-end (HACL\* is proven memory-safe, side-channel-free, functionally correct). Runtime checks on the FFI shim eliminate undefined behavior in the place it's most likely to occur.
- The marketing claim becomes "carbon-native's security-critical core is formally verified." This is the seL4-aspirational language; few desktop frameworks could match it (none currently do).
- A class of subtle bugs is structurally eliminated. Implementation-level proofs catch the bugs TLA+ misses (the spec is correct; the Rust deviates from it). Verified parsers catch the parser-differential bugs property-based testing misses. Verified crypto catches constant-time violations and side-channel leaks that aren't visible at the functional level.
- The audience that values this — government / defense / regulated industries / aerospace — gets a credible answer to "is this safe to use." Carbon-native could plausibly be deployed in contexts Tauri and Electron cannot.

**What it costs:**
- Multi-decade research, in literal terms. The Project Everest team has been working on HACL\*, EverParse, EverCrypt, and Vale since 2016 with funding from Microsoft Research, INRIA, and CMU. Verus has been under development since 2022 with funding from Microsoft Research and the University of Washington. seL4 took 10+ person-years for the initial verification and continuing maintenance ever since. Adopting these tools at the level needed to actually verify carbon-native would consume a substantial fraction of the project's engineering capacity for years, with no v1 ship at the end of it.
- The Rust verification ecosystem (Verus, Kani, Creusot, Prusti) is research-grade. Verus is the most production-leaning of them, but as of late 2025 it still has rough edges — proofs that worked last release fail this release, the standard library coverage is incomplete, the build-system integration is fragile. Adopting Verus as a primary engineering tool means coupling the project's velocity to a research project's release cadence.
- The maintenance burden is permanent. A verified capability check has to *stay* verified across every change to the cap state machine, the realm table, the dispatcher, the codegen. Every PR that touches the verified core has to re-run the proofs and possibly update them. This is a real ongoing tax that compounds.
- HACL\* migration on the Rust desktop side is genuinely fragile. The `hacl-star` crate has been moving toward production-readiness for years but isn't there yet for all the primitives we need. Falling back to `aws-lc-rs` for the unverified primitives leaves us with a hybrid that's harder to reason about than either pure choice.
- EverParse generates C, primarily. Rust output is in flux. The generated parser then has to be wrapped in a Rust API, and the wrapper isn't verified, which means the verification claim is "the parser is verified, but the bridge to the rest of the codebase is hand-written." Bridge bugs are a real failure mode (the source material's `16-formal-verification.md` lists this explicitly).
- The team capability gap is enormous. Verus, EverParse, Kani each require specialist knowledge. Hiring or training people who can credibly maintain proofs across multiple tools is hard; the global pool of engineers with deep experience in all three is in the dozens, not the thousands.
- The cost-of-failure misalignment is the real argument. seL4 is verified because it runs in autonomous vehicles, defense systems, and medical implants where a bug kills someone. CompCert is verified because Airbus's flight control software depends on it. HACL\* is verified because Mozilla and the Linux kernel team need crypto that doesn't leak. carbon-native is a desktop UI framework. The cost of a capability-check bug in carbon-native is "an attacker who already had a foothold can do something they couldn't have done." That's a real harm, but it's not a flight-control-system harm. The verification ROI doesn't pencil out the same way.

**What comparable projects do:**

- **seL4**: full verification of a 10k-line microkernel. Multi-person-decade effort. Funding from DARPA, NICTA, OK Labs, CSIRO Data61. The reference for "what's possible."
- **CompCert**: full verification of a C compiler in Coq. 20+ person-years. Production users include Airbus.
- **Project Everest** (HACL\*, EverCrypt, EverParse, Vale, miTLS): a multi-institution research effort with continuous funding since 2016. Ships in Firefox NSS, the Linux kernel WireGuard, Microsoft Azure's QUIC stack. The effort to produce a verified primitive remains person-months, even with the toolchain mature.
- **Tezos** uses Coq for parts of its smart-contract language verification. Niche.
- **Cardano** has a long-running Haskell + formal-methods practice. Niche.
- **AWS** uses Verus and Kani at small scale on specific safety-critical kernels (AWS Encryption SDK, parts of the firecracker microVM). Documented; not whole-system.
- **No desktop framework** ships at Position C. Not Tauri. Not Electron. Not Slint. Not Flutter. Not Qt. Not Sciter. Not Photino. Not WebUI. The overlap with desktop is empty.

**The pattern:** Position C has been done, repeatedly, by teams with research funding and decade horizons working on systems where the cost-of-failure is "people die" or "billions of dollars at risk." No desktop UI framework lives there. There's no precedent for a small team shipping a desktop framework with end-to-end verification, because the math doesn't work out: the cost-of-failure isn't high enough to justify the cost-of-verification, and the engineering capacity isn't available for a small team.

**Effort:** infeasible for a small team in v1 timescales. Lower bounds: 6–12 person-months for the TLA+ + Verus path on the cap core alone, 4 person-months for EverParse integration, ongoing maintenance dwarfing all other engineering. We would not ship v1 in 2026 or 2027 if we picked this. We would also lose Bet 1 (the perf differentiator) to the engineering distraction.

## What the cost-of-failure says

The quiet load-bearing argument here is the one in the Position C cost analysis: **verification ROI scales with cost-of-failure**. seL4 is verified because the cost of a microkernel bug in autonomous vehicles is human lives. CompCert is verified because the cost of a compiler bug in flight-control software is human lives. HACL\* is verified because the cost of a crypto bug in Firefox is millions of users' security, and Mozilla has the resources to invest accordingly. AWS verifies S3 control-plane operations because the cost of a metadata bug at S3's scale is "trillions of API calls go wrong, billions of dollars of damage."

Carbon-native is a desktop framework. The worst-case cost of a capability-check bug is: a malicious-but-trusted plugin (which our threat model already accepts cannot be defended against in v1) escalates from "abuses its declared capabilities" to "abuses an undeclared capability through a runtime check bypass." The user-facing harm is on the order of "a single user's data is exfiltrated." Real harm, certainly. Not flight-control harm.

Against this, Position B is plausibly the right ROI level. TLA+ is the highest-leverage verification investment per dollar; it catches the design-level bugs that would ship and would be hard to find any other way; it has a known, bounded cost; the resulting marketing claim is real and credible; the maintenance burden is manageable. Position A is also plausibly right if we judge that even Position B is over-investment relative to the actual user benefit. Position C is implausible regardless; it's a research project disguised as an engineering choice.

The temptation is to treat Position C as the rigorous answer and feel that anything less is cutting corners. That framing is wrong. The rigorous answer is whichever option gets the best safety-per-dollar against the actual threat model, and for carbon-native that is almost certainly A or B.

## Comparison table

| Dimension | A: nothing | B: TLA+ for cap core | C: full Verus / Kani / EverParse |
|---|---|---|---|
| Capability-core bug class caught | testing-discoverable bugs | spec-level + design-level bugs | spec + implementation + parser + crypto |
| IPC parser-differential bugs | fuzzing-discoverable | fuzzing-discoverable | structurally eliminated |
| Crypto side-channel bugs | trust upstream library | trust upstream library | structurally eliminated (HACL\*) |
| Marketing claim | "thoroughly tested" | "TLA+-specified, machine-checked" | "formally verified" |
| Audience that values it | every developer | security-conscious enterprise | regulated industries, government |
| Initial cost | $0 | ~2 person-weeks | ~6–12 person-months minimum |
| Ongoing cost per release | $0 | ~1 person-week | continuous ~30%+ of cap-team time |
| Specialist hire required | no | helpful, not required | yes, multiple |
| Tooling maturity | production | production | research-grade for Rust |
| Spec/impl drift risk | n/a | real, mitigatable | structurally addressed |
| Comparable desktop framework | Tauri, Electron, Slint | none | none |
| v1 ship feasibility | yes | yes (with 2-week budget) | no |
| Bet 1 (perf differentiator) | preserved | preserved | jeopardised by engineering distraction |
| Bet 4 (security differentiator) | weakened | strengthened | strengthened (but at unaffordable cost) |

## What carbon-native already gets, regardless

Some things in the verification stack are "use a vetted upstream" rather than "verify yourself," and we get those at all three positions:

- **`aws-lc-rs` for crypto.** FIPS 140-3 validation, audited, used at AWS scale. Not end-to-end verified, but well-tested. The upgrade path to `hacl-star` for verified primitives exists; we don't have to take it now.
- **`rustls` for TLS.** Memory-safe by Rust's type system, audited, deployed at scale.
- **Property-based testing with `proptest`** on canonicalisation routines, scope matching, lockfile emit determinism. Cheap, finds the bugs it finds.
- **`cargo-fuzz` on the IPC parser** with continuous corpus evolution. Catches crash-bugs and panics; misses some classes that EverParse would catch structurally.
- **Type-system tricks** for capability handling. Phantom types binding handles to realms (`Handle<R: Realm, T>`), affine types via take-by-value functions for non-copyable authorities, opaque struct wrappers preventing direct construction. These are not formal proofs but eliminate large classes of bugs at zero runtime cost. Adopt regardless.
- **`#![forbid(unsafe_code)]`** at the crate level for everything except the FFI shim crate. Most of carbon-native lives in safe Rust by Rust's structural guarantee, which is a kind of memory-safety proof through the soundness of the type system (formalised by RustBelt, MPI-SWS).

These are baseline. The question this file asks is what we add on *top* of them.

## What the question really is

Stripping away the noise, the question is: **what's the marginal value of a TLA+ specification of the capability state machine, vs the alternative use of those 2 person-weeks?**

If the marginal value is "we catch design-level bugs we'd otherwise ship, and our security claim becomes meaningfully stronger to a meaningful audience": Position B. Take the 2 weeks. Most of AWS's TLA+ adoption is justified by exactly this argument and the AWS team has been clear that the 2014 TLA+ paper underestimated the long-term value.

If the marginal value is "we feel more rigorous but the bugs we catch are bugs we'd find anyway through testing, and the audience that cares about TLA+ specifically is small": Position A. Save the 2 weeks; spend them on `proptest` corpus expansion, fuzzing budget, structured-error UX. Empirical security at the level of mainstream desktop frameworks.

If the marginal value is "the security claim is the project's reason for existence and we're willing to ship years late to get it right": Position C. Not a real option for v1; not a real option for v1.x; possibly a real option for v2 if a specific customer with regulated-industry requirements pays for it.

## Prior-art summary by precedent

If you index this decision by "which other project's verification posture do I want to match":

- **Want to match Tauri / Electron / Slint / Flutter**: Position A. Empirical security only. The desktop-framework norm.
- **Want to match AWS S3 / Cosmos DB / MongoDB / Confluent Kafka**: Position B. TLA+ for the load-bearing state machine, conventional engineering for everything else. The "production system at scale" norm.
- **Want to match Project Everest / seL4 / CompCert**: Position C. Full verification of the security-critical core, multi-decade horizon. The "research project funded by an agency" norm.

There is no comparable project at Position C in the desktop-framework space, because no desktop framework's cost-of-failure justifies it.

## My recommendation if you want one — but I'm not making the call

You said don't choose for you, and I won't. But I'll flag where I'd lean and why.

I'd lean Position B if (and only if) we judge the capability state machine to be the genuine load-bearing security feature of the project and we want the marketing claim to be defensible against a security-conscious enterprise procurement reviewer. The 2 person-weeks is a small bet. The downside is small (2 weeks of engineering elsewhere) and the upside is real (design-level bug detection, plus a marketing claim no other desktop framework can match). The maintenance burden is manageable.

I'd lean Position A if we judge that v1's job is to prove the framework works at all, and rigour can wait. Most of the value of TLA+ accrues *after* the state machine is stable; doing it during v1's design churn means specifying a moving target. There's a credible argument that Position B is correct *for v1.5 or v2*, after the cap state machine has settled, rather than for v1.

I'd reject Position C without much deliberation. It's not a real option for our project shape. The verification-ROI math doesn't pencil out for a desktop framework with a small team and a months-not-decades horizon. If carbon-native ever wins a contract that justifies it (a specific aerospace or defense customer with regulatory requirements paying for full verification of the cap core), we revisit. Until then, Position C is researcher-bait, not engineering.

The honest framing: **if Bet 4 (security as the differentiator) is the bet you most want to defend, Position B is the cheapest credible defense. If you'd rather spend the 2 weeks on something else, Position A is defensible and is what every comparable project ships.**

Don't pre-decide. Tell me which way you're leaning, and I'll write the consequences across `capability-codegen.md` and `permission-lockfile.md`. If it's B, that means a `spec/capability-state-machine.tla` file exists at the repo root, the spec is referenced from the codegen file, and the security WG owns its maintenance. If it's A, the prose specification in `capability-codegen.md` is the source of truth and we lean harder on `proptest` and integration tests.

## The question for you.

Is the marginal claim "the capability state machine is specified in TLA+ and machine-checked against four safety properties" worth 2 person-weeks of senior engineering time, recurring at ~1 person-week per minor release, plus the specialist-skill maintenance burden it imposes? If yes: Position B. If no: Position A. Position C is not a real choice for v1 and we don't need to dwell on it.

## Open sub-questions

These don't depend on which position you pick, but they're related and worth keeping in mind:

1. **Should we adopt `hacl-star` Rust bindings for crypto regardless of position?** It's a separate decision from "do we verify our own code." The bindings have been moving toward production-readiness; if they cross the threshold during v1, we could swap from `aws-lc-rs` for verified-crypto-on-the-cheap. Probably v1.x, not v1.

2. **Type-system tricks vs runtime checks for capability handling.** `Handle<R: Realm, T>` phantom typing eliminates wrong-realm misuse at compile time. This is structural, not formal-methods, and we should adopt it regardless of position. Documented in `capability-codegen.md`'s implementation section.

3. **Property-based testing budget.** Independent of A/B/C, how much do we run? `proptest` at 10k cases per CI run plus 1M cases nightly is the AWS-Rust-team's documented baseline. Probably we adopt that as our floor.

4. **`cargo-fuzz` corpus management.** A growing corpus over time accumulates value. v1 runs `cargo-fuzz` on the IPC parser, the section-table walker, the lockfile parser, the capability-name interner, the path canonicalisation routine. Each gets its own corpus, persisted across CI runs, contributing to detection over time.

5. **If we adopt Position B, does the spec live in the carbon-native repo or in a separate `carbon-native-formal` repo?** The AWS pattern is repo-coupled (specs live alongside the code they specify). The Project Everest pattern is separate-repo (research-paced specs versus production-paced code). For a small team, repo-coupled is probably right; the spec evolves with the code. Decided when Position B is picked.
