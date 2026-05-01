# Configuration Languages

> Plugin manifests, framework config, build-time settings, theme tokens — every Tauri-like project ships a half-dozen config surfaces, and "YAML with custom includes" is how every CVE-of-the-month starts. The right choice is a config DSL that is *total* (no infinite loops), *typed* (mistakes caught early), *hermetic* (no surprise I/O), and ideally *codegens* typed bindings into Rust and TypeScript so the same schema flows through the whole stack.

## Pkl
**What it is:** Typed config language (Apple) with classes, modules, validation, and codegen to Swift/Kotlin/Java/Go/etc.
**Superpower:** Codegens typed bindings for many languages from one source. Defaulted fields, computed properties, amends/inheritance, excellent IDE support.
**Where it plugs in:** App + plugin manifest schemas; one source of truth, typed in Rust *and* TS.
**Maturity:** Apple-backed, v0.25+, rapidly adopted.
**Home:** https://pkl-lang.org

## CUE
**What it is:** Constraint-based config language (Google-origin); types and values unified in a lattice.
**Superpower:** Configs are constraints, not assignments — merging is associative/commutative/idempotent. Decidable validation; cross-field invariants beat JSON Schema.
**Where it plugs in:** Plugin permission schemas, manifest validation, environment overlays (dev/staging/prod).
**Maturity:** Stable, growing adoption (Istio, Dagger, encore.dev).
**Home:** https://cuelang.org/

## Dhall
**What it is:** Total functional config language with hash-pinned imports.
**Superpower:** Strongly normalizing (cannot loop), no I/O modulo explicit imports, imports pinned to SHA-256 — supply-chain-safe configs.
**Where it plugs in:** Plugin manifests where supply-chain integrity matters more than ergonomics.
**Maturity:** Stable but small/quiet community.
**Home:** https://dhall-lang.org/

## Nickel
**What it is:** Modern config lang from Tweag (Nix-influenced) with gradual contracts.
**Superpower:** Contracts — runtime predicates that act like refinement types (`name | String | NonEmpty`). Mergeable records like Nix without the obscurity.
**Where it plugs in:** Plugin/permission schemas needing rich validation with helpful error messages.
**Maturity:** v1.x; smaller adoption.
**Home:** https://nickel-lang.org/

## KCL
**What it is:** CNCF Sandbox config lang aimed at K8s-style policy + config.
**Superpower:** Schemas with constraints (min/max/regex), OCI-distributable modules, K8s-friendly idioms.
**Where it plugs in:** Cloud-config focused; less relevant for a desktop framework. Skip unless you also ship cloud manifests.
**Maturity:** CNCF Sandbox.
**Home:** https://kcl-lang.io/

## Jsonnet
**What it is:** Data templating language (Google).
**Superpower:** Hermetic, pure, no I/O. Used by Grafana, k8s tooling.
**Where it plugs in:** Rarely the right pick — Pkl/CUE/Dhall all dominate it on the dimensions that matter (types, totality, validation).
**Maturity:** Stable, widely used.
**Home:** https://jsonnet.org/

## Starlark
**What it is:** Python-subset config language (Bazel, Buck2, Tilt).
**Superpower:** Hermetic, deterministic, no I/O, no recursion, frozen-after-load semantics — designed to be safely embedded.
**Where it plugs in:** Build hooks, plugin install scripts, anywhere users need to *script* (not just declare) config. `starlark-rust` (Meta) is solid.
**Maturity:** Production (Bazel, Buck2).
**Home:** https://github.com/bazelbuild/starlark

## HCL (HashiCorp)
**What it is:** Declarative config syntax for the Terraform/Vault/Consul universe.
**Superpower:** Familiar to a huge ops audience; expressions + blocks + interpolation.
**Where it plugs in:** Skip — designed for IaC, weak typing story, no codegen path that matches a framework's needs.
**Maturity:** Mature in HashiCorp ecosystem.
**Home:** https://github.com/hashicorp/hcl

## Recommendation for this framework

**Pkl is the winner for plugin manifests and framework config.** The killer feature is the codegen — write the schema once in Pkl, get typed Rust structs *and* typed TypeScript interfaces. That's exactly the two languages a Tauri-like framework binds together, so the maintenance ratio is uniquely favorable. Pkl also has classes, defaults, and amends-inheritance, which means your `manifest.pkl` can extend a `framework-base.pkl` and override fields without textual surgery. Apple shipping it as the config language for their internal mobile tooling means it will not bitrot.

**CUE is the runner-up and the right choice if you care more about policy than codegen.** CUE's lattice unification is genuinely better than Pkl for cross-field constraints ("if `permissions.fs.write` is true, then `manifest.scope` must be set") because the constraint-vs-assignment distinction is built into the language. If your framework leans hard on declarative permission validation, pick CUE; if it leans hard on multi-language codegen, pick Pkl. Most projects need codegen more than they need lattice unification.

**Dhall is the supply-chain-purist's pick.** Hash-pinned imports are unique among the contenders and they matter when plugin manifests transitively reference shared schemas. The community is small and the syntax is alien, so it's a hard sell unless your threat model puts manifest tampering at the top.

**Add Starlark when you need scripting.** Build hooks, plugin install steps, theme generators — anywhere users need a real loop or function. Don't conflate this with the config role; Starlark is *imperative* and that's the point. Use it sparingly, behind a sandbox.

Skip Jsonnet (dominated), KCL (cloud-flavored), HCL (no Rust/TS codegen path), and Nickel (great ideas, Pkl wins on momentum and tooling).
