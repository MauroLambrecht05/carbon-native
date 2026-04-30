# Smart Contract Languages — Concept-Level Inspirations Only

Smart-contract languages are designed under a unique threat model: code is published, attackers read it before users do, and a single bug equals millions in losses. That pressure produced unusually disciplined language designs around **linear resources, capability declarations, small auditable VMs, and built-in formal verification**. None of these languages should be embedded into a Tauri-like framework directly — their runtimes assume a blockchain, their toolchains assume an audit cycle, their economics assume gas. But the *patterns* they crystallise are worth stealing for plugin and permission systems where authorial intent has to survive across an untrusted boundary.

---

## Move (Aptos / Sui / Diem heritage)
**Best for:** Stealing the linear-resources pattern for capability handles.
**Superpower:** First-class **linear resources**. Coins, NFTs, capabilities literally cannot be duplicated or accidentally dropped except by their defining module — the type system enforces it. Module-private storage. Move Prover (SMT-based, Boogie/Dafny lineage) verifies functional correctness automatically.
**Honest tradeoff:** Tied to a blockchain VM with gas semantics; not embeddable as a general-purpose language. Hiring a Move developer for a desktop framework is a category error.
**Where it plugs in (Tauri-like context):** *Linear capabilities*. Model `FsWriteCap` and `NetworkCap` as types that can be moved but not copied — exactly Move's resource discipline, encoded as Rust types with a non-`Copy`, non-`Clone` wrapper. Move Prover's verification style inspires "audit the capability arbiter with Dafny" in the same way.
**Maturity:** Battle-tested on Aptos, Sui.
**Home:** https://aptos.dev/move/

## Michelson (Tezos)
**Best for:** Reference design for a small, formally specified plugin VM.
**Superpower:** Stack-based, statically typed, with a complete formalisation in Coq (Mi-Cho-Coq). Small enough that *the entire semantics is verifiable*. Higher-level languages (LIGO, SmartPy, Archetype) compile down to it.
**Honest tradeoff:** Stack-based assembly is brutal to read; that's why it has higher-level frontends. Tied to Tezos's gas/storage model.
**Where it plugs in:** Conceptual blueprint for "if we ever build a custom plugin VM, design it small enough to formally verify the semantics." Most teams should use Wasm (Wasmtime + Cranelift's verified codegen via ISLE) instead — but the Michelson lesson is the discipline of "small core, separately verified frontends."
**Maturity:** Battle-tested on Tezos since 2018.
**Home:** https://tezos.gitlab.io/active/michelson.html

## Aiken (Cardano)
**Best for:** Reference design for a "small, total, audit-friendly" functional contract DSL.
**Superpower:** Pure functional, total-by-default validators (cannot loop forever), Rust-influenced syntax, strong tooling (formatter, LSP, fuzzer). Compiles to Cardano's UPLC. Designed *expressly* to be audit-friendly.
**Honest tradeoff:** UTxO model is contract-specific. Language is small intentionally — power users will hit the wall. Not embeddable as a desktop scripting language.
**Where it plugs in:** Inspirational for any DSL the framework ships (manifest schemas, plugin policies, layout DSLs): keep it small, keep it total, ship great tooling early. The Aiken team's discipline around "we will not add features that hurt auditability" is the lesson.
**Maturity:** Mature on Cardano.
**Home:** https://aiken-lang.org/

## Pact (Kadena)
**Best for:** Stealing the `defcap` pattern for plugin capability declarations.
**Superpower:** Smart contract language with **built-in formal verification via Z3** (property-based contract specs verified at deploy time) and an explicit **capability model**: capabilities are first-class declarations (`defcap`), guarded by predicates, granted in scope, automatically released.
**Honest tradeoff:** Tied to Kadena's blockchain. Lisp-flavoured syntax. Hiring is niche.
**Where it plugs in:** **The `defcap` model is gold for plugin manifests.** Adapt Pact's pattern: a plugin declares which capabilities it requires (`defcap fs.read("path-prefix"))`); the host grants them in a scoped block; revocation is automatic when the scope exits. Encode this in your plugin manifest format and your Rust capability arbiter.
**Maturity:** Production on Kadena.
**Home:** https://docs.kadena.io/build/pact

---

## Recommendation

**The four lessons worth shipping into a Tauri-like framework:**

**(1) Linear resources for capability handles, from Move.** Capability tokens should be moveable but not copyable. A `FsWriteCap` granted to a plugin must be either consumed (used to perform a write) or explicitly released — never accidentally duplicated, never silently dropped without revocation. This is straightforward in Rust: implement `Drop` to revoke, refuse `Clone`, expose only consuming methods. The discipline is the point: stop thinking of permissions as ACL entries and start thinking of them as values that flow through a program with conservation laws. Move proves this scales to an entire economy on top of it.

**(2) Small, formally specified VM core, from Michelson.** When you reach for a custom plugin VM, the temptation is to make it expressive. The Michelson lesson is the opposite: make the core *boring and small enough that you can specify it formally*, then put the expressiveness in compilers that target it. For a Tauri-like framework, this argues against rolling a custom plugin bytecode and instead targeting Wasm — Wasmtime+Cranelift+ISLE already gives you a verified codegen path that no in-house VM will ever match. The discipline is "small core, multiple frontends," not "let's design our own bytecode."

**(3) Total-by-default DSLs, from Aiken.** Every DSL the framework ships — manifest schemas, plugin policies, theme expressions, layout pipelines — should be *total* (no infinite loops, no I/O) unless explicitly proven otherwise. This is the same discipline Dhall and Starlark bring to config; Aiken brings it to the contract layer. Shipping a Turing-complete YAML-with-includes is a CVE pipeline. Ship Pkl, CUE, Dhall, or Starlark instead, and grow towards Aiken-grade discipline if you ever build your own DSL.

**(4) Explicit `defcap` declarations, from Pact.** The plugin manifest should *declare* capabilities the way Pact does: name them, scope them, predicate them, grant them in a bracketed scope, revoke automatically. Encode this in the manifest format (Pkl with codegen, or CUE with constraints). The Rust capability arbiter then enforces the scope-and-revoke discipline at the IPC boundary. Pact proves the model is workable with thousands of contract authors of varying skill — exactly the population of a plugin marketplace.

**None of these languages ship in a Tauri-like framework.** They are concept-level imports, encoded as Rust types, manifest schemas, and proc-macros. Resist the urge to actually embed Move or Pact; resist the urge to design your own bytecode; do steal the four ideas above and document the heritage so future maintainers understand the discipline.
