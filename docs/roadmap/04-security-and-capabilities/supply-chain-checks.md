# Supply chain checks

The supply chain is the path from "developer types code into editor" to "user runs the binary on their machine." Most modern compromises don't touch the target's network or the target's hardware; they flow through a dependency the target trusts. xz-utils CVE-2024-3094 (a maintainer-level compromise that nearly shipped an SSH backdoor in major distros), event-stream/flatmap-stream (npm, 2018), CodeCov (2021), 3CX (2023), SolarWinds (2020), ua-parser-js (2021), node-ipc (2022), Ledger Connect Kit (2023), Polyfill.io (2024), tj-actions/changed-files (2025) are all examples. Carbon-native ships in three places that need integrity: the kernel binary, the plugins, and the apps developers build with the framework. Each is a separate pipeline.

This file describes the v1 supply-chain checks. It is not a thorough adoption of SLSA L4 with reproducible builds and Sigstore Rekor inclusion proofs and TUF five-role offline-root signing — that's the source material's aspiration (`features/security/04-supply-chain.md` covers it well) and it's the right v2+ direction. It is *not* the right v1 commitment. The discipline that ships in v1 is the cheap, high-leverage subset: the lints, the audits, the CI restrictions, the lockfiles, the build-script restrictions. The expensive infrastructure (SLSA L3, Sigstore Rekor, TUF) is v1.x and v2.

## What ships in v1

Five specific tools, integrated into CI and the build pipeline.

### `cargo-deny` on every PR

`cargo-deny check advisories bans licenses sources` runs on every pull request and fails the build on any error. The four checks do different jobs:

- **advisories**: cross-reference `Cargo.lock` against the RustSec database, fail if any dependency has an open advisory. Keeps known-vulnerable crates out of the dependency tree at the time of the PR. The database updates faster than our release cadence, so a fresh advisory can fail a previously-green PR — this is correct behaviour, the build needs the security context.
- **bans**: enforce a deny-list of crates we've decided not to use. Examples: alternative TLS implementations (we use `rustls`, not `native-tls` or `openssl`), alternative async runtimes if we end up not needing one (`async-std` is banned if we standardise on `tokio`), alternative crypto libs that aren't audited (`rust-crypto` is banned, ABANDONED). The list is curated by the security WG.
- **licenses**: enforce the allowed-license set. Apache-2.0, MIT, BSD-3-Clause, ISC, MPL-2.0, Unlicense. Not GPL, not AGPL, not "custom commercial license," not "no license." A new dep with an incompatible license fails CI.
- **sources**: enforce that crates come from the curated registry list. `crates.io` is allowed. Specific git URLs for crates we explicitly vendor are allowed via allowlist. Random GitHub URLs in `Cargo.toml` `git = ...` references are rejected. This kills the "typosquat in cargo via git URL" attack.

`cargo-deny` is fast (sub-second on a warm cache) and produces actionable diagnostics. The cost is maintenance: when an upstream crate changes its license or gets advisor'd, we have to react. The reaction is usually short (update the version, or replace the dep, or accept the advisory with documented rationale via `cargo-deny`'s exemption mechanism).

### `cargo-audit` on a daily schedule

`cargo-audit` runs as a scheduled CI job (cron-style, daily) against the committed `Cargo.lock`. New advisories get filed as issues against the carbon-native repo automatically. This catches the case where an advisory lands between PRs against an already-merged dependency.

The daily cadence is the right balance: more frequent (hourly) is noise; less frequent (weekly) is a window where a new advisory could land in a release. RustSec's advisory frequency is around 5–10 new entries per month, so daily checks find each one within 24 hours.

Issues opened by `cargo-audit` are triaged: critical advisories get same-day response (cherry-pick the fix or rev the dep); medium advisories within a week; low advisories within a month. The triage policy is documented in `SECURITY.md`.

### `cargo-vet` for sensitive crates

`cargo-vet` is the audit-pool model: humans sign off on specific dep versions, the audits get pooled across organisations (Mozilla, Google, etc.), and CI gates on "every dep has been audited by someone we trust." Full `cargo-vet` adoption — every transitive Cargo dep audited — is multi-month operational work that we don't sign up for in v1.

What we do adopt: `cargo-vet` for the *security-critical* subset of the dep tree. The crates that matter:

- The crypto stack: `aws-lc-rs` (or `ring`), `rustls`, `ed25519-dalek`, `chacha20poly1305`, `subtle`, `zeroize`, `secrecy`.
- The plugin loader: `libloading`, `goblin` (if we use it for ELF/PE walking).
- The IPC parser: `rmp-serde`, `serde`, `serde_bytes`.
- The keychain: `keyring`.
- The capability machinery: anything in our own `carbon-capabilities` crate, anything that touches realm cap tables.

For these crates, every version bump goes through a `cargo-vet` audit entry. We subscribe to the Mozilla and Google audit pools, so most vetted versions are already audit-recorded by someone we trust. The remaining unvetted versions need a human (a Carbon maintainer) to read the diff against the previous version and sign off.

Vetting the entire dep tree is the v1.x or v2 expansion. v1 vets the security-critical subset.

### `npm` lockfiles, `ignore-scripts=true`, and frozen lockfile in CI

The JS side has its own supply-chain story. The build pipeline uses Bun (per `01-cli/`), which uses `bun.lockb` for lockfile resolution. We additionally insist on:

- `pnpm-lock.yaml` or `bun.lockb` checked in, with `frozen-lockfile` semantics in CI (a PR that doesn't update the lockfile alongside `package.json` fails).
- `ignore-scripts=true` set globally in `.npmrc` and `bunfig.toml`. Postinstall scripts are blocked by default. The few packages that genuinely need a postinstall (typically native modules) are reviewed individually, and an exemption is added with explicit rationale.
- The full integrity hash (sha512 in modern lockfile formats) for every package. Lockfile integrity check on install fails if a package's bytes don't match the recorded hash.
- A network-restricted CI environment (see below) so that even if a postinstall slipped through, it couldn't exfiltrate.

The `ignore-scripts=true` setting is the single highest-leverage npm supply-chain mitigation. The doc-warned anti-pattern (`bad practises/07§9`) is "rely on `cargo audit` alone" and the npm equivalent is "rely on `npm audit` alone" — both miss build-time exfiltration via postinstall. Killing postinstall structurally is what closes that vector.

### Network-restricted CI for `build.rs` execution

`build.rs` is Cargo's build-script mechanism: arbitrary Rust code that runs at build time, with the build machine's environment and network access. A malicious dep can use `build.rs` to exfiltrate developer credentials, plant backdoors in build artifacts, or pivot to other systems on the build machine.

The defense is structural: CI runs builds in a network-restricted container. Specifically:

- Egress allowed only to `crates.io`, the npm registry, and the carbon-native artifact-publishing endpoints. All other egress is blocked at the container's network namespace level.
- Ephemeral runners: each build runs on a fresh container; nothing persists between PRs.
- No long-lived secrets in the build environment except the artefact-publishing token; signing keys live elsewhere (in a separate signing job that the build artifact passes through after build).
- `build.rs` execution is tracked via `cargo-acl` or equivalent (a cargo subcommand that audits build-script behaviour). Forbidden actions: network calls, subprocess invocations beyond a small allowlist (`cc` for compiling C glue, `pkg-config` for system-library detection).

The combination is what closes the build-machine-compromise pipe. An attacker who gets a malicious dep into the tree can compute things at build time, but can't talk to the network from inside the build container, and can't write to anything that persists past the build. The artifact that comes out of the build is what was specified by the source code; exfiltration paths are closed.

This is what SLSA L2/L3 calls "hosted, hardened, isolated builders." We're getting most of the value with the network-restricted container, without the full SLSA L3 attestation chain. The full attestation is v1.x.

## SBOM generation

We generate a Software Bill of Materials (CycloneDX format) per release: a machine-readable list of every dep that contributed to the release artifact, with versions and license info. The SBOM is published alongside the release on GitHub Releases at a stable URL.

Why CycloneDX over SPDX: CycloneDX has better tooling support in the Rust ecosystem (`cargo-cyclonedx`), and it's the format the EU Cyber Resilience Act and US Executive Order 14028 are converging on. We generate both formats if cheap; CycloneDX is the one we commit to.

The SBOM is for downstream consumers (enterprise users running compliance tools, security researchers cross-referencing against vulnerability feeds). It's not a security mechanism on its own; it's transparency. A future automated check can cross-reference our SBOM against OSV (Open Source Vulnerabilities) and tell us which of our shipped releases contain a newly disclosed CVE.

## Vendored dependencies

For releases (not for development builds), we `cargo vendor --locked` the entire Cargo dependency tree into the repo. The vendored tree is signed alongside the release. This means:

- A reproducible build can re-build from the vendored source without going to crates.io. Defends against a registry compromise (someone yanks or replaces a crate version we depend on).
- Auditors can review the actual code shipping in a release without trusting the registry.
- Future-self can rebuild old releases when the registry no longer hosts the relevant versions.

The cost is repo size: vendoring carbon-native's deps adds 100–200 MB at release time. We don't keep vendored trees in the development branch; we generate them per release in a separate release branch or via release tarballs.

For the kernel and first-party plugins, vendoring is mandatory at release time. For user apps using carbon-native, vendoring is documented as a recommended practice but not enforced; their app, their call.

## What we explicitly defer to v1.x and v2

Each of these is real and useful; each is also operational discipline that's expensive to set up wrong. Doing them at v1 means doing them badly; deferring lets us do them right.

**SLSA L3 attestation.** The full SLSA L3 (hardened, isolated builds with non-falsifiable provenance, attestation lists every input). GitHub Actions provides SLSA L3 builders out of the box via `slsa-framework/slsa-github-generator`. Adopting it requires re-architecting our release workflow to consume the attestations, and downstream consumers don't yet have tooling to verify them. v1 ships the network-restricted CI (which is most of L2/L3's value); v1.x adds the formal attestation chain.

**Sigstore + Rekor.** Keyless signing via OIDC, with signatures published to the public Rekor transparency log. The model is right ("the signing identity is bound to the GitHub Actions workflow, not to a stolen key"), but Sigstore's adoption in the Rust desktop ecosystem is still building. v1 ships traditional Ed25519 signing with a single root key (rotatable through the update channel). v2 considers Sigstore once the verifier-side tooling is available across all the platforms we support.

**Reproducible builds.** Same source produces bit-identical binary on different machines. Worth doing eventually, but requires `SOURCE_DATE_EPOCH` discipline, sorted file ordering in archives, deterministic linker output, vendored C deps with deterministic configure. The Tauri team has invested years in this and is still finding edge cases. v1 ships "consistent enough that diffs between two CI runners flag suspicious changes"; v1.x or v2 ships "bit-identical on third-party verifiers."

**Full TUF for plugin distribution.** Five-role key model with offline root, threshold signing, snapshot rotation. The right answer for a public plugin marketplace; over-engineered for v1's "plugins ship as paths in the repo or as URL+sha downloads from a developer's site." v1 ships Ed25519 signing; v2 considers TUF if/when a marketplace is on the table.

**`cargo-vet` on the entire tree.** Auditing every transitive dep is multi-month operational work and requires either dedicated reviewer time or subscribing deeply to the audit pools. v1 vets the critical subset (crypto, plugin loader, IPC parser, keychain, cap machinery); full coverage is v1.x as the dependency-review WG matures.

**`cargo-mutants` on the security-critical core.** Mutation testing finds tests that would pass even if the underlying logic is wrong. Useful for the cap-check core; expensive to set up and maintain. v1 ships unit tests + property tests (`proptest`) on the cap core; v1.x adds `cargo-mutants` weekly runs.

**`miri` and `cargo-careful` for unsafe code.** `miri` checks for undefined behavior in `unsafe` blocks; `cargo-careful` ships sanity checks in standard-library-style code. Both useful for the FFI-heavy parts (plugin loading, IPC frame parsing). v1 enables `miri` on the FFI shim crate; full project-wide `miri` is v1.x as the build time becomes manageable.

## What we never ship

A couple of explicit no-go items:

- **Telemetry on the carbon-native CLI itself.** No "anonymous usage statistics" beacon. No "phone home for security advisory." Per the security guardrails, never. Users find advisories through the GitHub releases or through `cargo-audit` running locally.
- **Auto-downloaded toolchains at build time.** `carbon doctor` reports missing tools and prints install URLs; it does not download and execute anything. Per `bad practises/06§2`, the "curl | sh" pattern is the documented anti-pattern.
- **Trust-on-first-use for plugin signing keys.** The first time a user installs a plugin, the public key is recorded; subsequent updates verify against it. We don't do TOFU; we require the key to be in `carbon.toml [publishers]` or in the system trust store at first install. TOFU is a documented vulnerability against the "user installs plugin while connected to attacker's wifi" case.

## The full release-time verification chain

When a release goes out, the chain a user can verify is:

1. Download `carbon-mini-vX.Y.Z.zip` from GitHub Releases.
2. Verify the OS-native signature (Authenticode on Windows, codesign on macOS, GPG on Linux).
3. Verify the Carbon-internal `.carbon_sig` (Ed25519 over the binary content + manifest).
4. Verify the SBOM matches the binary (the SBOM has a hash of the binary; the binary has a hash of the SBOM).
5. Optionally, verify the vendored source tree at `carbon-mini-vX.Y.Z-src.tar.gz` produces the same binary when built per the documented recipe.

Each layer adds value; (5) is the v1.x-or-later expensive layer (full reproducible builds). (1)–(4) ship at v1.

For plugins, the equivalent chain is: GitHub Release (or wherever the plugin author publishes) → plugin author's Ed25519 signature → SHA-256 of the plugin DLL → match against `carbon-plugins.lock` entry. Detailed in `code-signing-strategy.md`.

## Operational discipline

A few practices that don't fit cleanly into any tool but are part of the supply-chain story:

**Reviewers always look at dep diffs.** A PR that bumps `tokio` from 1.42 to 1.43 has a `Cargo.lock` diff; the reviewer skims for unexpected indirect changes. A PR that adds a brand-new dep gets a higher level of scrutiny — the security WG signs off. Same shape as a sensitive code review.

**Fresh deps go through a 30-day soak.** A new direct dep (one we add to `Cargo.toml`) gets opened as an issue with the security tag, sits for 30 days while we watch for new advisories, and only then lands. This catches the "fresh malicious crate published yesterday" case (it doesn't have to be a 0-day; we just have to not be the first user). Critical-path deps can skip the soak with explicit security-WG approval.

**Indirect deps don't go through the soak.** If `tokio` 1.43 happens to bring in a new transitive crate, that's the same as `tokio` 1.43's vetting risk; we trust the upstream maintainers' choice. If we wanted full transitive control, we'd vendor; we don't, except at release.

**Maintenance is a line item.** The cargo-deny denylist, the cargo-vet audit pool, the SBOM publication pipeline, the network-restricted CI image — each is a thing that breaks when the world changes (new advisory, license change, registry layout change). We allocate a fixed fraction of engineering time to keep the supply-chain machinery green; budgeting for it explicitly avoids the drift.

## Effort

`cargo-deny` initial setup with denylist: ~3 days. `cargo-audit` daily-job CI: ~1 day. `cargo-vet` on the critical subset (initial audit run, then ongoing): ~1 week initial, ongoing budget. npm `ignore-scripts=true` + lockfile discipline: ~2 days. Network-restricted CI: ~1 week (writing the container, configuring egress rules, validating the build still works). SBOM generation: ~3 days. Vendored release tooling: ~1 week. Documentation in `SECURITY.md`: ~3 days. Total: ~4 weeks for the v1 set.

## Failure modes

**Advisories firing on PRs.** A new RustSec advisory drops between merges; the next PR fails on an unrelated `cargo-deny advisories` check. Mitigation: triage workflow that fast-tracks advisory-driven dep bumps. The friction is correct; we don't want to ignore advisories.

**`cargo-vet` audit pool gaps.** A dep's new version isn't in the Mozilla or Google pool yet; a maintainer has to audit. Mitigation: budget a few hours per week for audits; subscribe to multiple pools.

**Network-restricted CI breaking legitimate builds.** A dep's `build.rs` legitimately pulls a dependency artefact at build time. Mitigation: explicit egress allowlist, with each entry justified in a CI config comment. If a dep needs network for a legitimate reason, we either pre-fetch the artefact or replace the dep.

**SBOM/vendored-tree drift.** The SBOM and the vendored tree get out of sync (one regenerates, the other doesn't). Mitigation: the release workflow regenerates both atomically; a divergence is a release-blocker.

**License changes upstream.** A crate we depend on changes from MIT to AGPL between minor versions. Mitigation: `cargo-deny licenses` catches it; we either rev to a different fork, replace the dep, or (rarely) accept the license change.

## What v1.0 success looks like

`cargo-deny` runs on every PR and is in good standing. `cargo-audit` runs daily and produces actionable issues that get triaged. `cargo-vet` covers the security-critical subset (crypto, plugin loader, IPC parser, keychain, cap machinery). npm uses lockfiles with `ignore-scripts=true`. CI runs in a network-restricted container with documented egress allowlist. Releases ship with a CycloneDX SBOM at a stable URL. The vendored source tree is published alongside binary releases. `SECURITY.md` documents the triage policy and links to the CI configs. The carbon-native team has a security WG with documented responsibilities and a budget for ongoing dep review.

We don't claim "no compromise can ever happen." We claim a defensible v1 supply-chain posture: the cheap high-leverage subset is in place, the expensive operational discipline (SLSA L3, Sigstore Rekor, full reproducible builds, TUF) is on the v1.x roadmap with realistic prerequisites.

## Open sub-questions

1. **What's the security WG's actual decision-making structure?** A single point of contact who reviews all PRs is a bottleneck; a flat group is unaccountable. Probably 2–3 maintainers with rotating primary, documented in `SECURITY.md`. v1 ships the policy; the WG is built as we add maintainers.
2. **Does carbon-native ship its own audit registry or contribute to existing pools?** Probably contribute (Mozilla and Google pools are already mature). Adding our own would fragment audit effort.
3. **What's the policy for `unsafe` in dependencies?** A crate with significant `unsafe` (e.g., `bumpalo`, `crossbeam`, `tokio`) is necessary; `cargo-geiger` flags new `unsafe` usage. v1 bans unreviewed `unsafe` in our own crates (`#![forbid(unsafe_code)]` per module unless explicitly reviewed); we're more lenient on dependencies because rejecting them all is impractical.
4. **How do we handle "the maintainer of a critical dep is compromised" cases (xz-style)?** Detection is hard ex ante; the mitigations are reproducible builds, the audit-pool model, and incident response. v1 doesn't ship a special tool for this; we rely on community detection.
5. **Should we ship our own carbon-native registry for plugins to v1, or keep plugins as path/URL?** v1 keeps plugins as path/URL with `carbon-plugins.lock`; a registry with full TUF backing is v1.x at earliest, more likely v2. Detailed in `03-plugin-system/distribution-format.md`.
