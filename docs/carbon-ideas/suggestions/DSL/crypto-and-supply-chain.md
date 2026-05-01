# Crypto and Supply Chain DSLs

> A framework that runs untrusted plugins inherits a supply-chain problem of its own making. The good news: every part of this stack has a battle-tested or formally-verified DSL ready to embed. Don't roll crypto, don't invent provenance schemas, don't write a custom signing protocol — the boring, standardized choices are also the secure ones.

## Noise Protocol Framework
**What it is:** DSL-style notation for designing secure handshake protocols.
**Superpower:** Pattern notation (`Noise_XX`, `Noise_IK`, etc.) — pick a pattern, get a known-good handshake with documented security properties (mutual auth, forward secrecy, identity hiding).
**Where it plugs in:** IPC channel between webview process and native broker, or any cross-process auth. `snow` crate in Rust.
**Maturity:** Production (WireGuard, Lightning Network, WhatsApp, I2P).
**Home:** https://noiseprotocol.org/

## HACL* / EverCrypt
**What it is:** Verified crypto primitives written in F*/Low*.
**Superpower:** Memory safety, functional correctness, secret-independence (constant-time) all proven. Curve25519, Ed25519, ChaCha20-Poly1305, SHA-2/3, HKDF, Blake2.
**Where it plugs in:** Drop-in for any verified crypto need — plugin signature verification, IPC encryption, key derivation. Rust bindings via `hacl-star`. Already in Firefox NSS.
**Maturity:** Production (Firefox, Linux WireGuard, Tezos).
**Home:** https://hacl-star.github.io/

## Cryptol
**What it is:** Galois-developed DSL for specifying crypto algorithms.
**Superpower:** Specs are executable AND verifiable. SAW (Software Analysis Workbench) proves equivalence between Cryptol spec and C/Java/LLVM impl — used by AWS for s2n-tls.
**Where it plugs in:** If you implement crypto in-house (don't), Cryptol+SAW lets you prove your impl matches a spec. Better: just embed HACL*.
**Maturity:** Production-ish in defense/AWS contexts.
**Home:** https://cryptol.net/

## Jasmin
**What it is:** High-assurance, high-speed crypto implementation DSL.
**Superpower:** Predictable assembly output, Coq-verified safety/constant-time/correctness. Verified ChaCha20, Poly1305, Curve25519, Kyber.
**Where it plugs in:** Same niche as HACL*; the Formosa Crypto project ships Jasmin-verified primitives. Pick one verified-crypto stack — don't mix.
**Maturity:** Research-grade with shipped verified primitives.
**Home:** https://github.com/jasmin-lang/jasmin

## SLSA Provenance
**What it is:** Supply-chain Levels for Software Artifacts — provenance attestation schema.
**Superpower:** Standardized in-toto attestation describing how an artifact was built. Levels 1-4 ladder from "claim a builder" to "two-party review + reproducible."
**Where it plugs in:** Mandatory for a plugin store — every artifact ships with SLSA provenance, runtime checks the attestation before load.
**Maturity:** SLSA v1.0 (2023); GitHub Actions provenance generators stable.
**Home:** https://slsa.dev/

## in-toto Layouts
**What it is:** Supply-chain attestation framework — declarative pipeline policies.
**Superpower:** Layout DSL says "build steps must be performed by these keys in this order"; verifier checks final artifact's link metadata satisfies the layout. Underpins SLSA.
**Where it plugs in:** Plugin-build requirements ("must be built by signed-builder, must pass linter step"). Plugin loader verifies the layout proof.
**Maturity:** CNCF graduated; used by Datadog post-SolarWinds reforms.
**Home:** https://in-toto.io/

## Sigstore (cosign / Fulcio / Rekor)
**What it is:** Keyless signing for OSS artifacts using OIDC + transparency log.
**Superpower:** Sign without long-lived keys (Fulcio short-lived certs from OIDC), append to Rekor log. `cosign verify --certificate-identity` binds artifact to expected signer.
**Where it plugs in:** Plugin signatures — let plugin authors sign via GitHub OIDC, verify identity at install time, audit history via Rekor.
**Maturity:** Production (Kubernetes, npm provenance, PyPI).
**Home:** https://www.sigstore.dev/

## TUF (The Update Framework)
**What it is:** Threat-model-driven update framework spec.
**Superpower:** Multi-role key separation (root, targets, snapshot, timestamp); survives compromise of any single key role. Defends against rollback, freeze, mix-and-match attacks.
**Where it plugs in:** Plugin and framework update channels. Notary, Docker Content Trust, Python PEP 458 are built on it.
**Maturity:** CNCF graduated; production (Datadog Agent, RubyGems).
**Home:** https://theupdateframework.io/

## CycloneDX / SPDX
**What it is:** SBOM standards.
**Superpower:** Machine-readable bill of materials for vulnerability scanning + license compliance.
**Where it plugs in:** Ship SBOM with each plugin; auto-scan against OSV/GHSA at install. Required by EU CRA and US EO 14028.
**Maturity:** Production.
**Home:** https://cyclonedx.org/ ; https://spdx.dev/

## OSV / OSV-Scanner
**What it is:** Open Source Vulnerability schema + scanner (Google).
**Superpower:** Unified vulnerability format across npm/PyPI/crates/Go/Maven; lockfile-aware scanning.
**Where it plugs in:** Run osv-scanner against plugin lockfiles at submission time. Also against the framework's own deps in CI.
**Maturity:** Production.
**Home:** https://osv.dev/

## GUAC
**What it is:** Graph for Understanding Artifact Composition — aggregates SBOMs + SLSA + vuln data into a queryable graph.
**Superpower:** "Which deployed artifacts contain vulnerable transitive dep X?" — at scale.
**Where it plugs in:** Backend for plugin-store security dashboards.
**Maturity:** OSS, growing.
**Home:** https://guac.sh/

## age / SOPS
**What it is:** File encryption (age) + structured-secrets encryption (Mozilla SOPS).
**Superpower:** age replaces GPG with "one obvious way to do it"; SOPS encrypts only values in YAML/JSON — diffable, reviewable secrets.
**Where it plugs in:** Shipping signed+encrypted plugin manifests, or framework-level encrypted-config. age has Rust impl (`rage`).
**Maturity:** Production.
**Home:** https://age-encryption.org/ ; https://github.com/getsops/sops

## Recommendation for this framework

**For crypto, the answer is HACL* via the `hacl-star` Rust crate.** Don't even consider rolling your own — the pile of CVEs in homegrown crypto is decades deep. HACL* gives you Curve25519, Ed25519, ChaCha20-Poly1305, SHA-2/3, HKDF, Blake2, all formally verified for memory safety, correctness, and constant-time. Firefox ships it in NSS, Linux WireGuard ships it, and the Rust binding is straightforward. Cryptol and Jasmin are alternative stacks with similar guarantees; pick one and stick to it. **Use the Noise Protocol Framework for any handshake** — `Noise_XX` for mutual auth + forward secrecy is the WireGuard answer to "secure two-party channel" and `snow` is a clean Rust impl.

**For supply chain, the stack is SLSA + Sigstore + TUF.** They compose: TUF for the update channel (multi-role keys, rollback protection), Sigstore for signing identity (OIDC-backed, no long-lived keys, transparency log), SLSA + in-toto for build provenance (verifiable claims about how the artifact was built). All three are production-tested and CNCF-blessed. Don't try to substitute any one for another — they solve different threats.

**Plugin loader checklist:** verify Sigstore signature → check Rekor log entry → validate SLSA provenance → run OSV scan against the bundled SBOM → only then hand the WIT capability set to Wasmtime. Each check is a one-line library call; together they shut down most realistic supply-chain attacks.

**For SBOMs, pick CycloneDX over SPDX** — slightly better tooling momentum and EU CRA explicitly references it. Generate them at build, ship them as attestations, query them through GUAC for fleet visibility.

**Use age + SOPS only for shipping encrypted config.** OS keychains (Keychain, DPAPI, Secret Service) are the right primary store for runtime secrets — don't reinvent that wheel; integrate. age is appropriate when secrets need to be checked into a repo or transmitted over an untrusted channel.

The honest tradeoff: this stack adds friction. Plugin authors will complain. The friction is the point — it's what stops a typo-squatting attack from owning every desktop running your framework.
