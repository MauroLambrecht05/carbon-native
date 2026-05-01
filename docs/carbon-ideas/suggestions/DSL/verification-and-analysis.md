# Verification and Static Analysis DSLs

> Beyond the formal-modeling DSLs in `state-machines-and-modeling.md`, there's a tier of static-analysis and lightweight-verification DSLs aimed at *production source code*: pattern-match for CWE patterns, write taint queries, encode refinement constraints, run them in CI on every PR. These are the realistic next step after "we have unit tests."

## Semgrep
**What it is:** Pattern-based code search using language-aware AST patterns.
**Superpower:** Rules look like the code they match (`$X.execute("..." + $Y)`); easy to author, run in CI. Big rule registry of CVE/CWE patterns; supply-chain rules for npm/pip/cargo.
**Where it plugs in:** Direct CI fit — write framework-specific rules ("plugin code must not import `std::process`", "IPC handler must validate origin") and ship to plugin authors.
**Maturity:** Production OSS; huge rule library.
**Home:** https://semgrep.dev/

## CodeQL
**What it is:** GitHub's variant analysis — query code as a database with QL (Datalog-flavored).
**Superpower:** Deep dataflow + taint tracking; powers GitHub Advanced Security; found dozens of high-impact CVEs.
**Where it plugs in:** Framework-aware taint queries: "any data flowing from webview-msg-input to native-FS-call without passing through validator." Free for OSS repos.
**Maturity:** Production at GitHub scale.
**Home:** https://codeql.github.com/

## Soufflé / Datalog
**What it is:** High-performance Datalog engine for program analysis.
**Superpower:** Underpins many points-to / taint analyses (Doop). Decidable, fast.
**Where it plugs in:** Backend for custom static analyses if Semgrep/CodeQL are too shallow. Niche.
**Maturity:** Mature in academic + some industrial use.
**Home:** https://souffle-lang.github.io/

## Frama-C / ACSL
**What it is:** C source verification platform with the ACSL spec language.
**Superpower:** Spec-then-prove via WP plugin; used in Airbus, EDF (nuclear).
**Where it plugs in:** Only if shipping C glue code that must be formally verified. Otherwise skip.
**Maturity:** Production in safety-critical industries.
**Home:** https://frama-c.com/

## Coccinelle / SmPL
**What it is:** Semantic patches for C — used heavily in Linux kernel.
**Superpower:** Express bug patterns + auto-fix as a "semantic patch."
**Where it plugs in:** Niche — only if you have a meaningful C surface to maintain.
**Maturity:** Mature, Linux-kernel-grade.
**Home:** https://coccinelle.gitlabpages.inria.fr/website/

## Egglog
**What it is:** Equality saturation framework via e-graphs.
**Superpower:** Discovers rewrites that beat hand-tuned heuristics — used in Cranelift's egraph mid-end, Herbie, Dr.LoJekyll.
**Where it plugs in:** If you build your own DSL/IR, egglog gives you world-class optimization for cheap. Not a static-analysis tool per se, but the inference engine that lets a small team punch above its weight.
**Maturity:** Active research, used in Cranelift production.
**Home:** https://egraphs-good.github.io

## Liquid Haskell refinements (concept)
**What it is:** Refinement types on plain Haskell — predicates checked by SMT.
**Superpower:** Annotate types with predicates (`{n:Int | n >= 0 && n == len xs}`), SMT enforces them at call sites. Catches off-by-one and bounds bugs at compile time.
**Where it plugs in:** Inspiration for IPC payload validation — refinement-typed schema annotations on commands ("URL must match scheme allowlist") could be SMT-checked at build.
**Maturity:** Mature research tool.
**Home:** https://ucsd-progsys.github.io/liquidhaskell

## Infer (Meta)
**What it is:** Separation-logic-based static analyzer.
**Superpower:** Proves absence of null-deref, leaks, etc. on Java/C/C++/Hack at Meta scale via Pulse + bi-abduction.
**Where it plugs in:** Direct analyzer (not a DSL) for native plugin code in C/C++.
**Maturity:** Production at Meta; OSS.
**Home:** https://fbinfer.com/

## Kani / Creusot / Prusti (Rust verification)
**What it is:** Suite of Rust verification tools — Kani is bounded model checker (AWS, CBMC-based); Creusot uses Why3; Prusti uses Viper.
**Superpower:** Verify panic-freedom + small properties on the Rust core *in CI* without leaving Cargo.
**Where it plugs in:** Drop Kani into CI to assert no-panic and bounded-overflow on critical code paths (capability arbiter, IPC dispatcher).
**Maturity:** Kani production-ish; others research-grade.
**Home:** https://model-checking.github.io/kani/

## Verus
**What it is:** Rust-language proof system (research, MSR + CMU).
**Superpower:** Write proofs *in Rust* about Rust code via `verus!` macro. SMT-backed.
**Where it plugs in:** High-leverage for verifying the IPC dispatcher / cap arbiter in-place without leaving Rust. Pre-1.0.
**Maturity:** Active development; small but growing.
**Home:** https://github.com/verus-lang/verus

## Dafny
**What it is:** Imperative-feeling verification language; AWS uses it for Cedar.
**Superpower:** SMT-backed pre/post/invariant proofs over C#-ish syntax. Compiles to C#, Java, Go, Python, Rust.
**Where it plugs in:** One-off verification of small critical components — verify your custom permission evaluator the way AWS verified Cedar.
**Maturity:** Production at AWS (Cedar, S3, KMS).
**Home:** https://dafny.org/

## Recommendation for this framework

**Semgrep + CodeQL in CI is the realistic baseline.** These two cover most of what a project actually needs from "static analysis": pattern rules ("no `std::process::Command::new` in plugin code") and taint queries ("webview input reaching FS write without validation"). Semgrep authoring is approachable enough that framework users will write their own rules; CodeQL is the heavy artillery for the framework maintainers' security CI. Run both. Add **OSV-Scanner** for the dependency layer (covered in `crypto-and-supply-chain.md`).

**For Rust-specific verification, start with Kani.** It's the most pragmatic of the trio — drops into Cargo, asserts panic-freedom and small properties on functions you decorate. Use it on the capability arbiter, the IPC dispatcher, and the manifest parser. **Verus** is the future bet for proving deeper properties (correctness of capability checks across composed plugins) — it's still pre-1.0, so reach for it when the team has someone who enjoys this work, not as a daily driver.

**Dafny is the right call for one-off verification of *the* critical component.** AWS used it for Cedar's evaluator, and that pattern transfers: if you ship a custom policy/permission engine, write the spec in Dafny, prove the soundness theorem, generate Rust. You don't need Dafny for everything — just for the piece where a soundness bug is fatal.

**Egglog is the under-the-radar power tool.** If the framework grows its own DSL or IR — animation timeline compiler, reactive query optimizer, layout solver — equality saturation gives you a state-of-the-art optimization pass without writing one. Cranelift uses it in production. Most projects never need it; the ones that do underestimate how much it saves.

**Steal Liquid Haskell's refinement-type idea even without Haskell.** A schema language that encodes "this string is a URL whose scheme is in the allowlist" and an SMT-backed validator at build time would catch a category of IPC bugs that ordinary type systems miss. Pkl contracts (see `configuration.md`) and CUE constraints get part of the way there; full SMT-checked refinements require either F* (with EverParse for parsers) or a custom tool. Track this; don't ship it day one.

Skip Frama-C/ACSL and Coccinelle (C-only, too niche), use Soufflé only as the engine if you write a custom analyzer, and treat **Infer** as a pure C/C++ tool to apply only to native plugin code, not the framework core. The framework core is Rust, and Rust verification's center of gravity is Kani/Verus.
