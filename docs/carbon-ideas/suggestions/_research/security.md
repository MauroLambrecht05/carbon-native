# Security-Focused Languages & DSLs — Research Dump

> Raw research notes for a Tauri-like framework (Rust + webview, native backend, untrusted webview frontend, plugin system, IPC bridge). Focus: capability systems, sandboxing, policy, secrets, supply chain, formal verification.

---

## 1. Capability-Secure Languages

### Pony
- **Strong at**: Actor-model concurrency with object capabilities and reference capabilities.
- **Security superpower**: Reference capabilities (`iso`, `val`, `ref`, `box`, `tag`, `trn`) statically guarantee data-race freedom and aliasing discipline. Causal messaging + capability-secure FFI boundary. No nulls, no exceptions that escape, no shared mutable state across actors without explicit cap.
- **Tauri-like fit**: Could model the IPC bridge as actors with `iso`/`val` messages — webview-origin actors get only `tag` capabilities (send-only) to native-trusted actors. Plugins instantiated as actors with restricted reference caps. Strong fit for "untrusted code calls trusted code" pattern.
- **Maturity**: Used in production at Wallaroo Labs (defunct) and a handful of HFT shops; community small but stable; LLVM-based. Considered alpha-mature, niche.
- **Home**: https://www.ponylang.io/

### E
- **Strong at**: The original object-capability language; inspired most modern ocap thinking.
- **Security superpower**: Pure ocap semantics — no ambient authority, every reference IS a capability. Vat model for distributed ocap (CapTP). Eventual-send (`<-`) prevents reentrancy attacks.
- **Tauri-like fit**: Conceptual reference more than direct embedding. The mental model (vats, near/far refs, no-globals) is exactly the discipline you want for plugin sandboxes. CapTP could inspire your IPC protocol design.
- **Maturity**: Effectively dormant as a language; influence lives on in Monte, Pony, Wasm component model, JavaScript SES/Hardened JS.
- **Home**: http://www.erights.org/

### Monte
- **Strong at**: Modern Python-flavored ocap language, descendant of E.
- **Security superpower**: Strict object capability discipline + auditors (compile-time predicates over object structure) + DeepFrozen for transitive immutability. Module loader requires explicit cap injection.
- **Tauri-like fit**: Auditor pattern useful as a plugin verification model. Probably too obscure to ship, but interesting conceptual library.
- **Maturity**: Research/hobby; very small community; not production-ready.
- **Home**: http://www.monte.monte-language.org/

### Austral
- **Strong at**: Systems language with linear types + capability-based effects.
- **Security superpower**: Linear types enforce resource use-exactly-once (closes file/socket leaks, prevents double-free, prevents reuse-after-revoke). Capabilities are first-class linear values — to do I/O you must hold a `RootCapability` and explicitly derive narrower caps. No ambient authority by design.
- **Tauri-like fit**: Excellent conceptual model for permission systems — "to read FS you need an `FsReadCap` value, derived from a parent cap, granted at plugin load." Linear caps prevent revoked tokens being reused. Closest to "what Tauri permissions wishes it could enforce statically."
- **Maturity**: Pre-1.0, single-maintainer (Fernando Borretti); spec is solid, compiler usable for small projects; not production.
- **Home**: https://austral-lang.org/

### Hardened JavaScript / SES (Agoric)
- **Strong at**: Capability-safe subset of JS via lockdown + Compartments.
- **Security superpower**: Freezes primordials, removes ambient authority (no `globalThis` access by default), Compartments give per-tenant sandboxes with explicit endowments. Foundation of MetaMask LavaMoat and Agoric's smart contracts.
- **Tauri-like fit**: Direct fit if your webview already runs JS — SES could harden the webview-side bridge so plugin JS only sees endowed caps. Pairs with a native cap broker.
- **Maturity**: Production at MetaMask, Agoric, Endo; TC39 Stage 1+ proposals (Compartments, Hardened JS).
- **Home**: https://github.com/endojs/endo

---

## 2. Memory-Safe Systems Languages (Beyond Rust)

### Vale
- **Strong at**: Memory-safe systems language using "regions" + generational references.
- **Security superpower**: Generational references give use-after-free safety without GC and without Rust's borrow-checker friction. Regions provide controlled shared mutability. Goal: memory safety with high single-threaded perf.
- **Tauri-like fit**: Plausible alternative to Rust for the trusted core if Rust's ergonomics block plugin authors. Region model could map onto plugin isolation.
- **Maturity**: Research/early; not production. Compiler exists, ecosystem minimal.
- **Home**: https://vale.dev/

### Hylo (formerly Val)
- **Strong at**: Mutable value semantics — no reference aliasing at the language level.
- **Security superpower**: "Subscripts" and `inout` parameters give controlled mutation without aliasing. No shared mutable state means no data races, no spooky-action-at-distance. Compiles via LLVM.
- **Tauri-like fit**: Conceptually clean for IPC payloads — value-semantics-by-default means messages can't carry hidden aliases that bypass sandbox boundaries. Too early to ship.
- **Maturity**: Pre-alpha research project (Dimi Racordon, Dave Abrahams). Active development.
- **Home**: https://www.hylo-lang.org/

### Ada / SPARK
- **Strong at**: Aviation/defense-grade safe systems programming with formal verification subset.
- **Security superpower**: SPARK is a verifiable Ada subset — proves absence of runtime errors (overflow, division-by-zero, array OOB), data flow correctness, and full functional correctness via SMT (gnatprove). Used in flight control, rail signaling, eVoting (Tokeneer).
- **Tauri-like fit**: Overkill for a desktop framework, but the *trusted kernel* of an IPC broker / capability arbiter could be SPARK-proven for absence-of-RTE and ACL invariants. Inspiration for what "verified core" looks like.
- **Maturity**: Decades-mature production language (DO-178C, EN 50128 certified projects). AdaCore commercial support.
- **Home**: https://www.adacore.com/sparkpro

### Zig (with safety mode)
- **Strong at**: Low-level systems lang, explicit allocators, no hidden control flow.
- **Security superpower**: Debug/ReleaseSafe modes catch UB at runtime (bounds, overflow, undefined enum, null deref). Explicit allocator passing makes resource accounting auditable. No hidden allocations.
- **Caveat**: Zig is *not* memory-safe by default — ReleaseFast/ReleaseSmall remove safety checks. No borrow checker, use-after-free is possible. Comptime + explicit allocators make sandboxing/quota easier than C/C++ but weaker than Rust.
- **Tauri-like fit**: Could write plugin runtimes where each plugin gets its own arena allocator (hard memory cap). Build system (`build.zig`) is more auditable than CMake. But for the trust kernel, Rust's compile-time guarantees beat Zig's runtime ones.
- **Maturity**: Pre-1.0; used by Bun, TigerBeetle, Ghostty.
- **Home**: https://ziglang.org/

### Cone
- **Strong at**: Experimental systems lang exploring permissions + regions (multiple memory strategies coexisting).
- **Security superpower**: Per-reference permissions (uni, mut, imm, const, mutx) and pluggable region allocators (single-owner, RC, GC, arena) in one language. Every ref is permission+region annotated.
- **Tauri-like fit**: Research inspiration; too early to use.
- **Maturity**: Research, single-author (Jonathan Goodwin), pre-alpha.
- **Home**: https://cone.jondgoodwin.com/

---

## 3. Formally Verified / Proof-Assistant-Adjacent

### F* (FStar)
- **Strong at**: ML-family dependently typed language with SMT-backed verification; extracts to OCaml/F#/C/Wasm.
- **Security superpower**: Used to write **HACL\*** (verified crypto library shipped in Firefox NSS, Linux kernel WireGuard) and **EverCrypt** / **EverParse** / **miTLS**. Refinement types + monadic effects + SMT proofs of memory safety, functional correctness, side-channel resistance (constant-time via Low\*).
- **Tauri-like fit**: Embed HACL\*/EverCrypt for verified crypto (signature checks on plugins, IPC encryption, key storage) — already done by Firefox. Could verify your manifest parser with EverParse to kill parser-shaped CVEs.
- **Maturity**: HACL\*/EverCrypt are production (deployed in Firefox, Linux, WireGuard); F\* itself is research-grade but well-supported by Microsoft Research / Inria.
- **Home**: https://www.fstar-lang.org/ ; https://hacl-star.github.io/

### Coq / Rocq (renamed 2024-2025)
- **Strong at**: Mature interactive theorem prover; foundation of CompCert (verified C compiler) and many seL4-adjacent works.
- **Security superpower**: Constructive proofs extractable to OCaml/Haskell. CompCert proves C→asm preservation. CertiKOS (verified kernel). Verdi (verified distributed systems).
- **Tauri-like fit**: Use for one-off verification of small critical components (capability arbiter, manifest validator). Not a day-to-day implementation language.
- **Maturity**: 30+ years; rebranded "Rocq" in 2024; very mature.
- **Home**: https://rocq-prover.org/

### Lean 4
- **Strong at**: Proof assistant *and* general-purpose functional language; strong metaprogramming, fast elaborator.
- **Security superpower**: mathlib4 + a growing ecosystem of program verification. Can write production-ish code (Lean is self-hosted in Lean 4) and prove it correct in the same language.
- **Tauri-like fit**: Could implement a verified policy evaluator or capability solver. Realistically aspirational for a shipped framework.
- **Maturity**: Lean 4 is production for proof work; runtime/codegen improving but not a typical app target.
- **Home**: https://lean-lang.org/

### Idris 2
- **Strong at**: Dependently typed pure functional language with quantitative types (QTT) — linearity + erasure built in.
- **Security superpower**: QTT lets you express "this value used exactly once" (linear caps), "this value erased at runtime" (compile-time-only proofs), "unrestricted." Effects system is first-class.
- **Tauri-like fit**: Best as a design reference for linear capability APIs. Idris 2 itself isn't production-targeted.
- **Maturity**: Research, single-maintainer-led (Edwin Brady), pre-1.0 but usable.
- **Home**: https://www.idris-lang.org/

### Agda
- **Strong at**: Dependently typed total functional language; strongest type system in mainstream-ish use.
- **Security superpower**: Total functions, no partiality, cubical type theory available. Excellent for spec-level reasoning about protocol correctness.
- **Tauri-like fit**: Spec/protocol verification (e.g., IPC protocol state machine). Not for impl.
- **Maturity**: Research; widely used in academia.
- **Home**: https://agda.readthedocs.io/

### Dafny
- **Strong at**: Imperative-feeling verification language (Microsoft Research, used heavily inside AWS).
- **Security superpower**: SMT-backed pre/post/invariant proofs over C#-ish syntax. Used to verify **AWS Cedar** authorization engine (formal proofs of soundness of policy evaluator) and S3 ShardStore. Compiles to C#, Java, Go, Python, Rust.
- **Tauri-like fit**: If you write a custom permission/policy evaluator, Dafny is the *most pragmatic* tool to actually verify it — AWS literally did this for Cedar. Could verify your IPC ACL engine.
- **Maturity**: Production at AWS (Cedar, S3, KMS). Approachable for verification newcomers.
- **Home**: https://dafny.org/

### ATS
- **Strong at**: Systems language with linear types + dependent types, compiles to C.
- **Security superpower**: Linear types prove resource lifetimes, dependent types prove array bounds and pointer arithmetic correctness. No GC, can replace C in critical sections.
- **Tauri-like fit**: Niche; only consider for ultra-constrained verified components.
- **Maturity**: Research/academic, very steep learning curve.
- **Home**: http://www.ats-lang.org/

### Why3
- **Strong at**: Verification platform — write WhyML, dispatch obligations to multiple SMT solvers (Z3, CVC5, Alt-Ergo) and proof assistants (Coq, Isabelle).
- **Security superpower**: Multi-prover orchestration; used as backend by Frama-C (C verification), SPARK (Ada verification). Generates auditable proof certificates.
- **Tauri-like fit**: Backend infrastructure, not a direct fit.
- **Maturity**: Mature research tool, used in industrial pipelines.
- **Home**: https://www.why3.org/

### Cryptol
- **Strong at**: Galois-developed DSL specifically for specifying crypto algorithms.
- **Security superpower**: Specs are executable AND verifiable. SAW (Software Analysis Workbench) proves equivalence between Cryptol spec and C/Java/LLVM impl — used by AWS for s2n-tls verification.
- **Tauri-like fit**: If you implement any crypto in-house (don't!), Cryptol+SAW lets you prove your impl matches a high-level spec. Better: just use HACL\*.
- **Maturity**: Production-ish in defense/AWS contexts; Galois maintains.
- **Home**: https://cryptol.net/

### Jasmin
- **Strong at**: High-assurance, high-speed crypto implementation DSL.
- **Security superpower**: Predictable assembly output, formally verified safety/constant-time/functional-correctness via Coq (EasyCrypt). Used for verified ChaCha20, Poly1305, Curve25519, Kyber implementations.
- **Tauri-like fit**: Same niche as HACL\* — embed verified crypto primitives. Pick one stack.
- **Maturity**: Research-grade, but real verified primitives shipped (Formosa Crypto project).
- **Home**: https://github.com/jasmin-lang/jasmin

---

## 4. Policy DSLs

### Rego (OPA — Open Policy Agent)
- **Strong at**: General-purpose declarative policy language, Datalog-flavored.
- **Security superpower**: Policy-as-code decoupled from app; CNCF graduated; huge ecosystem (Kubernetes admission, Terraform plan checks, microservice authz). Bundles + signed bundles for distribution.
- **Tauri-like fit**: Great fit for plugin permission policies — bundle a Rego ruleset with each plugin manifest, evaluate at IPC call time. WASM target means you can run the policy engine in-process. **Strong candidate for IPC ACL layer.**
- **Maturity**: CNCF Graduated, production at scale (Netflix, Pinterest, Capital One).
- **Home**: https://www.openpolicyagent.org/

### Cedar (AWS)
- **Strong at**: Authorization policy language designed for analyzability.
- **Security superpower**: Designed from day 1 to be **formally verified** (Dafny proofs of soundness, decidability of policy analysis — "does any input cause Allow?"). Schema-driven, RBAC + ABAC + ReBAC. Faster decisions than Rego for typical authz; analyzable for conflicts.
- **Tauri-like fit**: **Excellent fit for IPC permission system.** Cedar's analyzability means you can statically check "no plugin can ever escalate to admin" — exactly what a Tauri permission audit needs. Rust SDK exists (Cedar is written in Rust). Verified WebAssembly target.
- **Maturity**: Production at AWS (Verified Permissions, AVP). OSS since 2023, growing fast.
- **Home**: https://www.cedarpolicy.com/

### Casbin
- **Strong at**: Lightweight authz library with model-config DSL (PERM model).
- **Security superpower**: Pluggable models (ACL, RBAC, ABAC, RESTful) defined declaratively. Many language SDKs.
- **Tauri-like fit**: Pragmatic but less rigorous than Cedar/Rego — Casbin isn't formally analyzable. Could work for simple plugin perms.
- **Maturity**: Mature OSS, broad ecosystem.
- **Home**: https://casbin.org/

### Sentinel (HashiCorp)
- **Strong at**: Embedded policy-as-code for HashiCorp products (Terraform Cloud, Vault, Consul, Nomad).
- **Security superpower**: Imperative policy DSL with enforcement levels (advisory/soft-mandatory/hard-mandatory). Tight integration with HashiCorp stack.
- **Tauri-like fit**: Proprietary, not OSS — probably skip. Useful as a design reference for enforcement-level concept.
- **Maturity**: Production in HashiCorp ecosystem; commercial only.
- **Home**: https://www.hashicorp.com/sentinel

### SpiceDB / Zanzibar schema (AuthZed)
- **Strong at**: Google Zanzibar reimplementation — relationship-based access control (ReBAC).
- **Security superpower**: Schema language describes object relations and permissions as graph traversals; consistent zookies for read-after-write authz consistency. Built for "share this folder with X's team" semantics.
- **Tauri-like fit**: Overkill for plugin permissions (Zanzibar shines for multi-tenant SaaS), but if your app has user-shared resources (docs, projects) it's the right shape.
- **Maturity**: Production at AuthZed and many adopters; OSS Apache 2.
- **Home**: https://authzed.com/

### OSO Polar
- **Strong at**: Embedded authz with logic-language (Polar, Prolog-flavored) for app-level rules.
- **Security superpower**: Rules-engine approach embedded in your app; supports RBAC/ABAC/ReBAC. Strong developer ergonomics.
- **Tauri-like fit**: Plausible alternative to Rego/Cedar for in-process policy eval. Note: OSO has pivoted toward hosted "Oso Cloud"; OSS Polar status is less clear post-2023.
- **Maturity**: Mature library; commercial focus shift may affect OSS roadmap.
- **Home**: https://www.osohq.com/

### XACML
- **Strong at**: OASIS-standard XML policy language for authz.
- **Security superpower**: Standardized PEP/PDP/PIP/PAP architecture; rich attribute-based decisions; enterprise/government legacy.
- **Tauri-like fit**: Verbose, XML, dated. Skip unless integrating with enterprise IAM.
- **Maturity**: Mature but waning; superseded by Cedar/Rego in modern stacks.
- **Home**: https://www.oasis-open.org/committees/xacml/

### Biscuit
- **Strong at**: Bearer token format with embedded Datalog authz rules.
- **Security superpower**: Tokens carry attenuable Datalog policies — you can take a token and *derive a more restricted token offline* without round-tripping to issuer (capability attenuation). Cryptographically verifiable.
- **Tauri-like fit**: **Very interesting for plugin caps** — issue a biscuit at plugin load with broad rights, plugin (or host) attenuates per-call. Maps perfectly to ocap delegation.
- **Maturity**: Production-ish; Clever Cloud uses it; spec stable (v3).
- **Home**: https://www.biscuitsec.org/

### Macaroons
- **Strong at**: Google Research bearer creds with caveats (predecessor concept to Biscuit).
- **Security superpower**: HMAC-chained caveats; offline attenuation; contextual caveats (time, IP).
- **Tauri-like fit**: Same niche as Biscuit but older/less expressive.
- **Maturity**: Used at Google internally; libraries exist; less buzz than Biscuit.
- **Home**: https://research.google/pubs/macaroons-cookies-with-contextual-caveats-for-decentralized-authorization-in-the-cloud/

---

## 5. Cryptography DSLs / Verified Crypto

### HACL* / EverCrypt
- **Strong at**: Verified crypto primitives written in F\*/Low\*.
- **Security superpower**: Memory safety, functional correctness, secret-independence (constant-time) all proven. Curve25519, Ed25519, ChaCha20-Poly1305, SHA-2/3, HKDF, Blake2, P-256.
- **Tauri-like fit**: **Drop-in for any verified crypto need** — signature verification on plugin manifests, IPC channel encryption, key derivation. Rust bindings via `hacl-star` crate. Already shipping in Firefox NSS.
- **Maturity**: Production (Firefox, Linux WireGuard, Tezos).
- **Home**: https://hacl-star.github.io/

### Vale (the crypto one — different from the Vale language above!)
- **Strong at**: Verified assembly for crypto, sister project to HACL*.
- **Security superpower**: Hand-written asm for AES-GCM etc., verified for correctness + constant-time. Used in EverCrypt.
- **Tauri-like fit**: Already ships inside HACL\*/EverCrypt; no separate adoption needed.
- **Maturity**: Production via EverCrypt.
- **Home**: https://github.com/project-everest/vale

### Noise Protocol Framework
- **Strong at**: DSL-style notation for designing secure handshake protocols (think: WireGuard, Lightning Network BOLT-8).
- **Security superpower**: Pattern notation (`Noise_XX`, `Noise_IK`, etc.) — pick a pattern, get a known-good handshake with documented security properties (mutual auth, forward secrecy, identity hiding).
- **Tauri-like fit**: **Strong fit if your IPC crosses a process / network boundary** — use Noise_XX or Noise_IK between webview process and native broker for mutual auth + FS. `snow` crate in Rust.
- **Maturity**: Production (WireGuard, Lightning, WhatsApp, I2P).
- **Home**: https://noiseprotocol.org/

### libsodium / NaCl (honorable mention, not a DSL)
- **Strong at**: Misuse-resistant crypto API.
- **Security superpower**: API design that prevents wrong nonce reuse, weak primitive selection, etc. Often paired with Noise.
- **Maturity**: Production everywhere.
- **Home**: https://doc.libsodium.org/

---

## 6. Sandboxing / WASM

### WebAssembly Component Model + WIT
- **Strong at**: Language-agnostic component interface DSL (WIT — Wasm Interface Types).
- **Security superpower**: Components have NO ambient authority — every import must be explicitly granted. Capability-based by construction. Linear handles in WIT model resources. Composition is sound.
- **Tauri-like fit**: **Top-tier fit for plugin sandbox.** Plugins compile to Wasm components, host grants WIT-typed capabilities (only the FS handle for plugin's data dir, only the network handle to specific origin). Wasmtime in Rust gives you fuel limits, memory limits, epoch interrupts.
- **Maturity**: Component Model preview2 stable; preview3 (async) in flight as of 2025-2026. Wasmtime production-grade; Bytecode Alliance momentum strong.
- **Home**: https://component-model.bytecodealliance.org/

### WASI (WebAssembly System Interface)
- **Strong at**: Capability-based POSIX-ish syscall layer for Wasm.
- **Security superpower**: Preopened directories — Wasm module can ONLY access directories the host explicitly hands it; no `/etc/passwd` traversal possible. WASI-NN, WASI-HTTP, WASI-Sockets all cap-based.
- **Tauri-like fit**: **The obvious plugin sandbox primitive.** Each plugin gets a preopened plugin-data dir + nothing else by default; new permissions = new preopens. Maps directly onto Tauri's existing scoped FS permission model but with hard kernel-style enforcement.
- **Maturity**: WASI 0.2 stable (2024); 0.3 in progress.
- **Home**: https://wasi.dev/

### Lucet
- **Strong at**: Ahead-of-time Wasm compiler, originally Fastly's CDN runtime.
- **Security superpower**: AOT compilation, fast cold start, designed for "thousands of tenant Wasm modules per process."
- **Tauri-like fit**: Largely subsumed by Wasmtime now; Lucet was archived/merged. Use Wasmtime.
- **Maturity**: Archived in favor of Wasmtime (2021).
- **Home**: https://github.com/bytecodealliance/lucet (archived)

### Wasmtime
- **Strong at**: Reference Wasm runtime in Rust (Bytecode Alliance).
- **Security superpower**: Fuzz-hardened, formally verified codegen via Cranelift's ISLE; epoch deadlines, fuel metering, memory limits, store isolation.
- **Tauri-like fit**: **The default choice for embedding Wasm sandboxes in a Rust framework.**
- **Maturity**: Production (Fastly, Shopify Functions, Cosmonic, Microsoft Hyperlight).
- **Home**: https://wasmtime.dev/

### Hyperlight (Microsoft)
- **Strong at**: Micro-VM for running Wasm/native guests with VT-x/AMD-V isolation, microsecond startup.
- **Security superpower**: Hardware virt boundary on top of Wasm sandbox — defense in depth.
- **Tauri-like fit**: Heavyweight for desktop, but conceptually relevant if plugin trust is very low.
- **Maturity**: Open-sourced 2024; Azure-internal use.
- **Home**: https://github.com/hyperlight-dev/hyperlight

---

## 7. Smart Contract Languages with Strong Security Stories

### Move (Aptos / Sui / Diem heritage)
- **Strong at**: Resource-oriented smart contract language with linear types.
- **Security superpower**: First-class **linear resources** — coins, NFTs literally cannot be duplicated or dropped except by their defining module. Module-private storage, formal **Move Prover** (SMT-based, Boogie/Dafny lineage) for functional correctness proofs.
- **Tauri-like fit**: Conceptually informative — linear resources are exactly the model for "this capability handle exists exactly once." Move Prover style verification could inspire IPC-handle correctness proofs. Not a direct embed.
- **Maturity**: Production on Aptos, Sui, Movement. Move Prover used in audits.
- **Home**: https://aptos.dev/move/

### Michelson (Tezos)
- **Strong at**: Stack-based, statically typed contract language designed for formal verification.
- **Security superpower**: Small semantics (Mi-Cho-Coq formalization in Coq), gas-metered, deterministic. Higher-level compilers (LIGO, SmartPy, Archetype) target it.
- **Tauri-like fit**: Reference for "design VM small enough to formally verify." If you ever build a custom plugin VM, look at Michelson before WASM-bytecode for verifiability.
- **Maturity**: Production on Tezos since 2018.
- **Home**: https://tezos.gitlab.io/active/michelson.html

### Aiken (Cardano)
- **Strong at**: Modern Rust-influenced functional lang for Cardano UTxO smart contracts.
- **Security superpower**: Pure functional, total-by-default validators, on-chain verification of UTxO state transitions. Strong tooling (formatter, LSP, fuzzer). Compiles to UPLC.
- **Tauri-like fit**: Limited — UTxO model is contract-specific. Of interest as a design reference for "small, total, audit-friendly DSL."
- **Maturity**: Production on Cardano since 2023; growing.
- **Home**: https://aiken-lang.org/

### Pact (Kadena)
- **Strong at**: Smart contract lang with built-in formal verification via Z3.
- **Security superpower**: Property-based contract specs verified at deploy time; capability-based authorization model (literally `defcap`).
- **Tauri-like fit**: Pact's `defcap` model is a clean design ref for capability declarations in plugin manifests.
- **Maturity**: Production on Kadena.
- **Home**: https://docs.kadena.io/build/pact

---

## 8. Configuration / IaC with Security Guarantees

### Dhall
- **Strong at**: Total functional configuration language.
- **Security superpower**: **Total** (no infinite loops), **no I/O** (modulo explicit imports), **import freezing** (imports pinned to SHA-256 — supply-chain-safe configs), strong normalization. "Programmable JSON" without Turing-complete risk.
- **Tauri-like fit**: **Excellent for plugin manifest format** — totality means manifest evaluation always terminates, hash-pinned imports prevent supply-chain swaps. Generate JSON/YAML for runtime.
- **Maturity**: Stable but small community; spec frozen-ish.
- **Home**: https://dhall-lang.org/

### Nickel
- **Strong at**: Modern config lang from Tweag (Nix-influenced) with gradual contracts.
- **Security superpower**: Contracts (runtime-checked types) for validating untrusted config. Lazy evaluation, merging semantics. Goal: bring Nix's expressivity to a standalone config lang.
- **Tauri-like fit**: Good for permission/manifest schemas with rich validation.
- **Maturity**: Pre-1.0 (1.x line shipping); used in some Nix-adjacent projects.
- **Home**: https://nickel-lang.org/

### CUE
- **Strong at**: Constraint-based config language (Google-origin) — types and values unified.
- **Security superpower**: Lattice-based type system: configs are constraints, not assignments. Decidable validation. Used by Istio, Dagger, encore.dev for schema enforcement.
- **Tauri-like fit**: **Strong fit for permission schema / manifest schema** — declare constraints once, validate any incoming manifest. Better than JSONSchema for cross-field invariants.
- **Maturity**: Stable, growing adoption.
- **Home**: https://cuelang.org/

### KCL
- **Strong at**: CNCF Sandbox config lang aimed at K8s-style policy + config.
- **Security superpower**: Type system, schema, constraints, OCI-distributable modules.
- **Tauri-like fit**: Cloud-config focused; less relevant for desktop framework manifests.
- **Maturity**: CNCF Sandbox; growing.
- **Home**: https://kcl-lang.io/

### Jsonnet
- **Strong at**: Data templating language (Google).
- **Security superpower**: Hermetic (pure, no I/O). Used by Grafana, k8s tooling.
- **Tauri-like fit**: Marginal — not as security-flavored as Dhall/CUE; no totality guarantee but is hermetic.
- **Maturity**: Stable, widely used.
- **Home**: https://jsonnet.org/

### Starlark
- **Strong at**: Python-subset config language (Bazel, Buck2, Tilt).
- **Security superpower**: Hermetic, deterministic, no I/O, no mutability after freeze. Designed to be safely embedded.
- **Tauri-like fit**: If you need scriptable but sandboxed config (e.g., plugin build hooks), Starlark is purpose-built. Rust impl `starlark-rust` from Meta is solid.
- **Maturity**: Production (Bazel, Buck2). starlark-rust mature.
- **Home**: https://github.com/bazelbuild/starlark

---

## 9. Static Analysis DSLs

### Semgrep
- **Strong at**: Pattern-based code search using language-aware AST patterns.
- **Security superpower**: Rules look like the code they match (`$X.execute("..." + $Y)`); easy to write, run in CI. Big rule registry of CVE/CWE patterns. Supply-chain rules for npm/pip/cargo.
- **Tauri-like fit**: **Direct CI fit** — write framework-specific rules ("plugin code must not import `std::process`", "IPC handler must validate origin") and ship to plugin authors. Could be part of plugin store ingest.
- **Maturity**: Production OSS (Semgrep Inc); huge rule library.
- **Home**: https://semgrep.dev/

### CodeQL
- **Strong at**: GitHub's variant analysis — query code as a database with a DSL (QL, Datalog-flavored).
- **Security superpower**: Deep dataflow + taint tracking; powers GitHub Advanced Security. Found dozens of high-impact CVEs.
- **Tauri-like fit**: Use to write framework-aware taint queries: "any data flowing from webview-msg-input to native-FS-call without passing through validator". Free for OSS repos.
- **Maturity**: Production at GitHub scale.
- **Home**: https://codeql.github.com/

### Soufflé / Datalog
- **Strong at**: High-performance Datalog engine for program analysis.
- **Security superpower**: Underpins many points-to / taint analyses. Doop framework for Java analysis. Decidable, fast.
- **Tauri-like fit**: Backend for custom static analyses if Semgrep/CodeQL are too shallow. Niche.
- **Maturity**: Mature in academic + some industrial use.
- **Home**: https://souffle-lang.github.io/

### Infer (Meta)
- **Strong at**: Separation-logic-based static analyzer.
- **Security superpower**: Proves absence of null-deref, leaks, etc. on Java/C/C++/Hack at Meta scale via Pulse + bi-abduction.
- **Tauri-like fit**: Direct analyzer rather than DSL; useful in CI for native plugin code in C/C++.
- **Maturity**: Production at Meta; OSS.
- **Home**: https://fbinfer.com/

### Frama-C / ACSL
- **Strong at**: C source verification platform (ACSL spec language).
- **Security superpower**: Spec-then-prove via WP plugin; used in Airbus, EDF (nuclear).
- **Tauri-like fit**: Only if shipping C glue code that must be verified.
- **Maturity**: Production in safety-critical industries.
- **Home**: https://frama-c.com/

### Coccinelle / SmPL
- **Strong at**: Semantic patches for C — used heavily in Linux kernel.
- **Security superpower**: Express bug patterns + auto-fix as a "semantic patch."
- **Tauri-like fit**: Niche — only relevant if you have legacy C surface to maintain.
- **Maturity**: Mature, Linux-kernel-grade.
- **Home**: https://coccinelle.gitlabpages.inria.fr/website/

---

## 10. Supply Chain DSLs

### SLSA Provenance
- **Strong at**: Supply-chain Levels for Software Artifacts — provenance attestation schema.
- **Security superpower**: Standardized in-toto attestation describing how an artifact was built (builder, source, deps). Levels 1-4 ladder of guarantees (L3 = hermetic build with tamper-resistant prov, L4 = two-party review + reproducible).
- **Tauri-like fit**: **Mandatory if you have a plugin store.** Every plugin artifact ships with SLSA provenance; runtime checks attestation before load.
- **Maturity**: SLSA v1.0 (2023); GitHub Actions provenance generators stable.
- **Home**: https://slsa.dev/

### in-toto Layouts
- **Strong at**: Supply-chain attestation framework — declarative pipeline policies.
- **Security superpower**: Layout DSL describes "build steps must be performed by these keys in this order"; verifier checks final artifact's link metadata satisfies layout. Underpins SLSA.
- **Tauri-like fit**: Use to express plugin-build requirements: "must be built by signed-builder, must pass linter step." Plugin loader verifies layout proof.
- **Maturity**: CNCF graduated; used by Datadog, post-SolarWinds reforms.
- **Home**: https://in-toto.io/

### Sigstore (cosign / fulcio / rekor) Policies
- **Strong at**: Keyless signing for OSS artifacts using OIDC + transparency log.
- **Security superpower**: Sign without long-lived keys (Fulcio short-lived certs from OIDC), append to public Rekor log. `cosign verify --certificate-identity` policies bind artifact to expected signer identity.
- **Tauri-like fit**: **Strong default for plugin signatures.** Don't invent your own PKI — let plugin authors sign via GitHub OIDC, verify identity at install time. Rekor gives auditable history.
- **Maturity**: Production (Kubernetes, CNCF, npm provenance, PyPI).
- **Home**: https://www.sigstore.dev/

### TUF (The Update Framework)
- **Strong at**: Threat-model-driven update framework spec.
- **Security superpower**: Multi-role key separation (root, targets, snapshot, timestamp), survives compromise of any single key role. Defends against rollback, freeze, mix-and-match attacks.
- **Tauri-like fit**: **Use for plugin/framework update channel.** Notary, Docker Content Trust, Python PEP 458, RubyGems built on TUF. Tauri's existing updater is much simpler than TUF — adopting TUF would be a big upgrade.
- **Maturity**: CNCF graduated; production (Notary, PyPI in progress, Datadog Agent).
- **Home**: https://theupdateframework.io/

### CycloneDX / SPDX (SBOM formats)
- **Strong at**: SBOM standards.
- **Security superpower**: Machine-readable bill of materials for vulnerability scanning + license compliance. Embed/attach to plugin artifacts.
- **Tauri-like fit**: Ship SBOM with each plugin; auto-scan against OSV/GHSA at install.
- **Maturity**: Production / required by EU CRA, US EO 14028.
- **Home**: https://cyclonedx.org/ ; https://spdx.dev/

### OSV / OSV-Scanner
- **Strong at**: Open Source Vulnerability schema + scanner (Google).
- **Security superpower**: Unified vulnerability format across npm/PyPI/crates/Go/Maven, lockfile-aware scanning.
- **Tauri-like fit**: Run osv-scanner against plugin lockfiles at submission time.
- **Maturity**: Production.
- **Home**: https://osv.dev/

### GUAC (Graph for Understanding Artifact Composition)
- **Strong at**: Aggregates SBOMs + SLSA + vuln data into a queryable graph.
- **Security superpower**: "Which of my deployed artifacts contain vulnerable transitive dep X?" — at scale.
- **Tauri-like fit**: Backend for plugin-store security dashboards.
- **Maturity**: OSS, growing.
- **Home**: https://guac.sh/

---

## 11. Secrets / Key Handling

### HashiCorp Vault + Vault Policies (HCL)
- **Strong at**: Secrets manager with policy DSL (Sentinel + Vault HCL policies).
- **Security superpower**: Dynamic secrets (short-lived DB creds), transit encryption (encryption-as-a-service so apps never see keys), Shamir-shared root key.
- **Tauri-like fit**: For desktop, overkill — but the *pattern* of "give app a token, app derives short-lived caps" is the model. Local equivalent: OS keychain + age/sops.
- **Maturity**: Production scale.
- **Home**: https://www.vaultproject.io/

### age / SOPS
- **Strong at**: File encryption with simple recipient model (age) + structured-secrets encryption (Mozilla SOPS).
- **Security superpower**: age replaces GPG with one obvious way to do it; SOPS encrypts only values in YAML/JSON — diffable, reviewable secrets.
- **Tauri-like fit**: For shipping signed+encrypted plugin manifests or framework-level encrypted-config. age has Rust impl (`rage`).
- **Maturity**: Production.
- **Home**: https://age-encryption.org/ ; https://github.com/getsops/sops

### Tink / Tink-Rust (Google)
- **Strong at**: Misuse-resistant crypto API.
- **Security superpower**: Keyset-based API; can't pick wrong primitive; supports KMS-backed master keys.
- **Tauri-like fit**: If you need higher-level crypto than HACL\* primitives.
- **Maturity**: Production at Google.
- **Home**: https://github.com/google/tink

### OS Keychain / Secret Service / DPAPI
- **Strong at**: OS-native credential storage.
- **Security superpower**: macOS Keychain (hardware-backed where available), Windows DPAPI / Credential Manager, Linux Secret Service / kwallet — OS handles key derivation from user login.
- **Tauri-like fit**: **The right primary store for desktop.** Tauri already exposes via plugins; keep using it — don't roll your own.
- **Maturity**: Production OS APIs.

### TPM / Secure Enclave / Platform attestation
- **Strong at**: Hardware-rooted keys.
- **Security superpower**: Keys never leave hardware; attestation proves a key lives on a real TPM/Enclave. macOS Secure Enclave, Windows TPM 2.0, Apple Passkeys.
- **Tauri-like fit**: For high-trust scenarios, sign IPC tokens / plugin install assertions with TPM-bound key. Not all desktops have it; degrade gracefully.
- **Maturity**: Mature OS-level APIs.

### age-plugin-yubikey / FIDO2 / Passkey
- **Strong at**: Hardware-backed user authentication.
- **Security superpower**: Phishing-resistant; private key never leaves device.
- **Tauri-like fit**: Optional plugin-author signing key on YubiKey; user-side passkey for sensitive actions ("approve plugin grant").
- **Maturity**: Production.

---

## 12. Honorable Mentions / Adjacent Tech

### seL4 / CHERI
- **seL4**: Formally verified microkernel (Coq/Isabelle proofs of functional correctness, integrity, confidentiality). Capability-based microkernel — every kernel object accessed only via cap. Reference design for "what a verified capability OS looks like."
- **CHERI**: Hardware capability extension (Arm Morello, lowRISC). Pointers carry bounds + permissions in hardware tags. Long-term: could provide hw-enforced isolation for Tauri-style native plugins.
- **Maturity**: seL4 production in defense; CHERI experimental hardware (Morello prototype boards).
- **Home**: https://sel4.systems/ ; https://www.cheri-cpu.org/

### Verus (Rust verification)
- **Strong at**: Rust-language proof system (research, MSR + CMU).
- **Security superpower**: Lets you write proofs *in Rust* about Rust code via `verus!` macro. SMT-backed.
- **Tauri-like fit**: **High-leverage for a Rust framework** — verify the IPC dispatcher / cap arbiter in-place without leaving Rust. Still pre-1.0.
- **Maturity**: Research, active development; small but growing.
- **Home**: https://github.com/verus-lang/verus

### Kani / Creusot / Prusti (Rust verification ecosystem)
- **Kani**: AWS-built bounded model checker for Rust (CBMC-based). Production-leaning.
- **Creusot**: Deductive verifier for Rust (Why3 backend).
- **Prusti**: Rust verifier built on Viper.
- **Tauri-like fit**: Mix-and-match. Kani is the most pragmatic "drop into CI and verify panic-freedom + small properties" tool.
- **Maturity**: Kani is production-ish; others research-grade.
- **Home**: https://model-checking.github.io/kani/

### Hardened-runtime / Code-signing platform stories
- macOS Hardened Runtime + Notarization, Windows SmartScreen + Authenticode, Linux flatpak portals — these are platform-level analogues of the capability story Tauri builds. Plugin framework should integrate with each (e.g., notarize the host binary; plugins sandboxed via WASI inside).

---

## 13. Cross-Cutting Themes for Synthesis

1. **Object capability is the unifying frame**: Pony, Austral, E/Monte, SES, WASI/Component Model, Biscuit, Cedar, Pact — all converge on "no ambient authority + caps as values." The synthesis doc should pick one canonical model.

2. **Two verification stacks worth taking seriously, both in production**:
   - F\*/HACL\*/EverCrypt — for crypto + parsers (Firefox, Linux WireGuard).
   - Dafny + Cedar — for policy/authz (AWS Verified Permissions).

3. **For policy DSL, the realistic choice is Cedar vs Rego**:
   - Cedar: analyzable, designed for authz, Rust-native, smaller surface.
   - Rego: more expressive, larger ecosystem, less analyzable.
   - Biscuit is the wildcard for *delegatable* caps.

4. **For plugin sandbox, Wasm Component Model + WASI is the obvious base layer**. Everything else is policy on top.

5. **Supply chain story = SLSA + Sigstore + TUF**, not pick-one. They compose: TUF for the update channel, Sigstore for signing identity, SLSA/in-toto for build provenance.

6. **Manifest format matters for security**: a Turing-complete YAML-with-includes is a CVE pipeline. Dhall, CUE, Starlark, or a tightly-typed JSON-Schema-validated format are the safe choices.

7. **Don't sleep on EverParse / verified parsers** — Tauri-shape frameworks die on parser bugs (manifest, IPC envelope, URL parsing). EverParse generates verified C/Wasm parsers from a 3D format spec.

---

## 14. Quick Index by "Where It Plugs Into a Tauri-Like Framework"

| Concern | Top picks |
|---|---|
| Plugin sandbox runtime | Wasmtime + WASI + Component Model |
| Plugin manifest format | Dhall or CUE; Starlark if scripting needed |
| IPC ACL / permission eval | Cedar (preferred, analyzable) or Rego |
| Delegatable per-call caps | Biscuit |
| Verified crypto primitives | HACL* / EverCrypt (via `hacl-star` Rust crate) |
| Mutual-auth IPC channel | Noise Protocol (`snow` crate) |
| Plugin signing | Sigstore (cosign + Fulcio + Rekor) |
| Update channel | TUF |
| Build provenance | SLSA + in-toto |
| Trusted-core impl language | Rust (+ Verus or Kani for verification) |
| Verified policy engine | Dafny (one-off proof of your evaluator) |
| OS-level secret storage | OS keychain (existing Tauri plugin) |
| Static analysis in CI | Semgrep + CodeQL; OSV-Scanner for deps |
| Hardware-backed keys | TPM / Secure Enclave / Passkey |
