# Verified and Safety-Critical Languages — When Correctness Beats Throughput

A Tauri-like framework has a small, terrifying core: the IPC dispatcher, the capability arbiter, the manifest parser, the cryptographic primitives. Bugs there are the CVEs that get the framework cancelled. This file is the menu of languages and proof systems for that surface — where you trade away weeks of throughput tuning for nights without a 0-day to patch.

---

## Ada / SPARK
**Best for:** A formally proven IPC kernel or capability arbiter in the spirit of Tokeneer.
**Superpower:** SPARK is a verifiable Ada subset: `gnatprove` discharges proof obligations for absence of runtime errors (overflow, division-by-zero, OOB), data flow correctness, and full functional correctness via SMT. Decades of DO-178C / EN 50128 deployments behind it (avionics, rail, eVoting).
**Honest tradeoff:** Verbose by 2026 standards; AdaCore tooling is commercial-friendly but not free; small talent pool; ramp-up is real.
**Where it plugs in (Tauri-like context):** A 1–2 KLOC trusted core component (the cap arbiter, the policy evaluator) compiled into the Rust process via FFI. Overkill for everyday code; appropriate for "if this is wrong, the framework is owned."
**Maturity:** Battle-tested (decades of safety-critical production).
**Home:** https://www.adacore.com/sparkpro

## Austral
**Best for:** A reference design for what a "Rust with linear capabilities" would look like.
**Superpower:** Linear types enforce use-exactly-once on resources (no double-free, no reuse-after-revoke). Capabilities are first-class linear values: to do I/O you must hold a `RootCapability` and explicitly derive narrower caps. No ambient authority, period.
**Honest tradeoff:** Pre-1.0, single-maintainer (Fernando Borretti), tiny ecosystem. Spec is solid; the compiler is usable for small projects only.
**Where it plugs in:** Inspiration for the *Rust API* of your capability layer — model `FsReadCap` as a linear-ish wrapper that can be derived but not duplicated. Don't ship Austral; ship its ideas.
**Maturity:** Emerging.
**Home:** https://austral-lang.org/

## Pony
**Best for:** A research-credible language whose reference capabilities are exactly the discipline plugin sandboxes need.
**Superpower:** Reference capabilities (`iso`, `val`, `ref`, `box`, `tag`, `trn`) statically prove data-race freedom and aliasing discipline. Per-actor heaps mean no stop-the-world GC. Causal messaging across actors with no shared mutable state.
**Honest tradeoff:** Niche community (Wallaroo Labs is gone), small ecosystem, Windows support has been intermittent, hiring is a problem. Production deployments exist but are rare.
**Where it plugs in:** Conceptual blueprint for plugin-as-actor design — webview-origin actors get only `tag` (send-only) capabilities to native-trusted actors. Pony itself probably doesn't ship; the cap-typed actor pattern does.
**Maturity:** Emerging / niche-production.
**Home:** https://www.ponylang.io/

## F\* (FStar)
**Best for:** Verified cryptography and verified parsers shipped into your Rust core.
**Superpower:** Refinement types + monadic effects + SMT proofs of memory safety, functional correctness, and constant-time behaviour. Used to build **HACL\***, **EverCrypt**, **EverParse**, **miTLS** — already in production in Firefox NSS and Linux kernel WireGuard.
**Honest tradeoff:** Steep learning curve. The implementation language is research-grade; you ship the *extracted* C / Wasm / Rust output, not F\* itself.
**Where it plugs in:** Drop in HACL\* via `hacl-star` for plugin signature verification, IPC channel encryption, key derivation. Generate your IPC manifest parser via EverParse and kill an entire CVE class on day one.
**Maturity:** Mature (extracted artifacts are production; F\* itself is research-supported by Microsoft Research / Inria).
**Home:** https://www.fstar-lang.org/  ·  https://hacl-star.github.io/

## Lean 4
**Best for:** Proving properties of small critical components — and writing them in the same language.
**Superpower:** Proof assistant *and* general-purpose functional language; metaprogramming powerful enough that Lean 4 is self-hosted. mathlib4 keeps growing as the largest formalised mathematics library on Earth.
**Honest tradeoff:** Codegen and runtime are improving but still not a typical app-shipping target. Day-to-day verification still demands a dedicated practitioner.
**Where it plugs in:** Specify your IPC protocol or capability solver in Lean, prove invariants, optionally extract to a reference implementation. Aspirational for shipped code, useful for spec-level verification.
**Maturity:** Mature for proof work, emerging for general-purpose code.
**Home:** https://lean-lang.org/

## Idris 2
**Best for:** Linear-and-erased capability tokens at the type level.
**Superpower:** Quantitative Type Theory (QTT) bakes linearity and erasure into the core: `1 FsRead` *must* be consumed exactly once; an `0 Proof` exists only at compile time and disappears at runtime. Effects system is first-class.
**Honest tradeoff:** Single-maintainer-led. Pre-1.0 in practice. Performance is not the goal. Ecosystem is small.
**Where it plugs in:** A design reference when you sketch your Rust capability API. Linear caps in Rust never reach Idris's elegance, but the model clarifies the target.
**Maturity:** Emerging / research.
**Home:** https://www.idris-lang.org/

## Coq / Rocq (renamed 2024–2025)
**Best for:** Foundational verification of small critical components.
**Superpower:** 30+ years of mature interactive theorem proving; foundation of CompCert (the only verified C compiler), CertiKOS, Verdi (verified distributed systems). Constructive proofs extract to OCaml or Haskell.
**Honest tradeoff:** Not a day-to-day implementation language. Tooling is venerable; learning curve is real; proofs are slower to write than code.
**Where it plugs in:** One-shot verification of a manifest validator or capability arbiter. Mostly Coq lives in the lineage of HACL\*/EverCrypt and CompCert that you transitively depend on.
**Maturity:** Mature.
**Home:** https://rocq-prover.org/

## Agda
**Best for:** Spec-level reasoning about protocol correctness when you want the strongest type system available.
**Superpower:** Total functions, no partiality, cubical type theory available. The cleanest dependently typed environment for stating "this protocol cannot deadlock."
**Honest tradeoff:** Implementation language only in the most extreme research scenarios. No mainstream production code is written in Agda.
**Where it plugs in:** Specification of an IPC state machine with a hand-extracted Rust implementation alongside. Niche.
**Maturity:** Research.
**Home:** https://agda.readthedocs.io/

## Dafny
**Best for:** Pragmatically verifying a permission/policy evaluator the way AWS Cedar did.
**Superpower:** SMT-backed pre/post/invariant proofs over C#-ish syntax. Used inside AWS to verify Cedar (the authorisation engine), S3 ShardStore, and KMS components. Compiles to C#, Java, Go, Python, *and Rust*.
**Honest tradeoff:** SMT verifiers occasionally need hand-holding (assertions, lemmas) that look surprising the first ten times. Microsoft and AWS commitments make it stable, but the centre of gravity is enterprise.
**Where it plugs in:** Implement your IPC ACL engine in Dafny, ship it transpiled to Rust, and you have a *proven-sound* authorisation evaluator — exactly what AWS shipped for Cedar. The most pragmatic verification entry on this list.
**Maturity:** Mature (production at AWS).
**Home:** https://dafny.org/

## ATS
**Best for:** Embedding linear-and-dependently-typed code where you absolutely cannot tolerate a memory bug.
**Superpower:** Linear types prove resource lifetimes; dependent types prove array bounds and pointer arithmetic correctness. Compiles to C, replaces C in critical sections.
**Honest tradeoff:** Brutal learning curve, very small community, error messages are famously unwelcoming.
**Where it plugs in:** Niche replacement for unsafe C glue. Most teams should reach for Rust + Verus/Kani instead.
**Maturity:** Research / academic.
**Home:** http://www.ats-lang.org/

---

## Recommendation

**Pick Dafny when you build a permission engine; pick HACL\*/EverCrypt when you need crypto.** Those are the two verification stacks already shipping at scale (AWS Cedar; Firefox / Linux WireGuard). Everything else on this list is interesting — none of the rest has the same evidence base of "runs in production with formal proofs behind it." A Tauri-like framework's two highest-CVE-density surfaces are the authorisation evaluator and any in-house crypto; both have a clear, off-the-shelf, production-credible answer.

**SPARK is the third realistic pick, and only for one specific component.** If you decide the capability arbiter is so critical that "tested" is not good enough, SPARK is the language that has been doing this since before Rust was named. Compile a SPARK kernel into your Rust process via FFI; everything else stays Rust. Don't try to write the whole framework in SPARK; you will hate yourself by month two.

**Lean 4, Coq/Rocq, Idris 2, and Agda belong to the spec layer.** Use them — if you use them at all — to model the IPC state machine and prove "no plugin can ever escalate" before you write the Rust. Then write the Rust. The proof artefact is a design document with teeth, not a shipped binary.

**Austral, Pony, and ATS are idea reservoirs.** Austral's linear capabilities are exactly the model you want for `FsReadCap`-style tokens; Pony's `iso`/`tag` reference capabilities are exactly the model you want for actor-based plugin sandboxes; ATS's linearity is what Rust grew up to be. Steal the patterns; ship Rust. The honest answer for a Tauri-like framework in 2026 is: trust Rust for memory safety, trust Wasm for sandboxing, trust Dafny+Cedar for policy, trust HACL\* for crypto, and treat anything else on this page as design inspiration.
