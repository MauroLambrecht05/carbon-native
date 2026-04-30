# Policy and Permissions

> The Tauri permission model is famously the part that ages worst. Hard-coded ACLs, allowlists in JSON, and `unsafeAllowAll: true` shipping in production are all symptoms of the same disease: the framework picks an enforcement scheme before it picks a policy DSL. The right move is to delegate to a real policy language, ideally one designed for *analyzability* — so you can statically prove "no plugin can ever escalate to filesystem write."

## Cedar (AWS)
**What it is:** Authorization policy language designed from day one to be formally analyzable.
**Superpower:** Dafny-verified soundness; decidable policy analysis (you can prove "no input causes Allow"); RBAC + ABAC + ReBAC in one schema; faster than Rego for typical authz.
**Where it plugs in:** IPC permission system, plugin capability checks, command-level authz. Rust SDK; Cedar itself is written in Rust.
**Maturity:** Production at AWS Verified Permissions; OSS since 2023.
**Home:** https://www.cedarpolicy.com/

## Rego (Open Policy Agent)
**What it is:** Datalog-flavored declarative policy language, CNCF graduated.
**Superpower:** Huge ecosystem (Kubernetes admission, Terraform, microservices), signed bundle distribution, WASM target so you can run the engine in-process.
**Where it plugs in:** Same niche as Cedar but more expressive and less analyzable. Use when policy logic exceeds Cedar's authz vocabulary.
**Maturity:** CNCF Graduated.
**Home:** https://www.openpolicyagent.org/

## Biscuit
**What it is:** Bearer token format with embedded Datalog rules and offline attenuation.
**Superpower:** Take a token and *derive a more restricted token offline* without round-tripping to the issuer — actual capability attenuation, cryptographically verifiable.
**Where it plugs in:** Per-call delegation. Issue a biscuit at plugin load with broad rights, attenuate per IPC call. Maps perfectly to ocap delegation.
**Maturity:** Production-ish (Clever Cloud); spec stable at v3.
**Home:** https://www.biscuitsec.org/

## Macaroons
**What it is:** Google Research bearer creds with HMAC-chained caveats (predecessor to Biscuit).
**Superpower:** Offline attenuation with contextual caveats (time, IP).
**Where it plugs in:** Same niche as Biscuit — older, less expressive, less buzz.
**Maturity:** Used at Google internally; libraries exist.
**Home:** https://research.google/pubs/macaroons-cookies-with-contextual-caveats-for-decentralized-authorization-in-the-cloud/

## OSO Polar
**What it is:** Embedded authz library with a Prolog-flavored rules language.
**Superpower:** Rules-engine ergonomics inside your app; supports RBAC/ABAC/ReBAC.
**Where it plugs in:** Plausible alternative to Rego/Cedar for in-process eval.
**Maturity:** Mature library, but OSO has pivoted toward hosted Oso Cloud — OSS roadmap is murky.
**Home:** https://www.osohq.com/

## Casbin
**What it is:** Lightweight authz library with a model-config DSL (PERM model).
**Superpower:** Pluggable models in declarative form; many language SDKs.
**Where it plugs in:** Pragmatic baseline if Cedar/Rego feel heavy. Not formally analyzable.
**Maturity:** Mature OSS.
**Home:** https://casbin.org/

## SpiceDB / Zanzibar schema
**What it is:** Relationship-based access control (ReBAC), Google Zanzibar reimplementation.
**Superpower:** Schema describes object relations as graph traversals; consistent zookies for read-after-write authz.
**Where it plugs in:** Multi-tenant resource sharing ("share this folder with X's team"). Overkill for plugin perms; the right shape for collab features.
**Maturity:** Production at AuthZed and adopters.
**Home:** https://authzed.com/

## Sentinel (HashiCorp)
**What it is:** Imperative policy DSL embedded in HashiCorp products.
**Superpower:** Enforcement levels (advisory / soft-mandatory / hard-mandatory) — useful design idea.
**Where it plugs in:** Skip — proprietary. Borrow the enforcement-level concept.
**Maturity:** Commercial only.
**Home:** https://www.hashicorp.com/sentinel

## XACML
**What it is:** OASIS-standard XML authz language.
**Superpower:** Standardized PEP/PDP/PIP/PAP architecture; enterprise/government legacy.
**Where it plugs in:** Skip unless integrating with enterprise IAM. Cedar/Rego have superseded it.
**Maturity:** Mature but waning.
**Home:** https://www.oasis-open.org/committees/xacml/

## Recommendation for this framework

**Cedar is the winner.** It was literally designed for the problem this framework has — analyzable, schema-driven authz that you can prove correct. AWS Verified Permissions formally proved Cedar's evaluator in Dafny; you cannot say that about Rego or anything else here. The Rust SDK is first-class because Cedar itself is Rust. The decidability property — "given this policy set, is there *any* input that yields Allow?" — is exactly what a plugin store reviewer wants to ask before publishing a permission grant.

**Pair Cedar with Biscuit for delegation.** Cedar tells you whether an actor *can* do X; Biscuit lets you mint a narrower, time-bounded, cryptographically-verifiable token *for that single IPC call*. The combination is "Cedar = policy, Biscuit = capability" and it maps directly onto the ocap discipline that WIT/WASI already provide for plugin sandboxing. Issue a biscuit at plugin load, attenuate per call, evaluate Cedar at the host boundary — three layers of defense, each formally meaningful.

Reach for **Rego** only when policies exceed Cedar's authz vocabulary (e.g., "this plugin's manifest must satisfy these structural constraints"). Skip OSO Polar (commercial pivot risk), Casbin (no formal story), XACML (legacy), and SpiceDB (overkill — but if your app *also* has user-shared resources, drop it in alongside).

The honest tradeoff: Cedar's schema discipline costs you a little authoring ergonomics versus Rego. That cost buys you the ability to run a static "no plugin can ever do X" check in CI before publishing. For a framework that lives or dies on its security story, that trade is unambiguous.
