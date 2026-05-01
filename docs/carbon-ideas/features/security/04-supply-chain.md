# 04 - Supply-Chain Integrity

## What it is

Supply-chain security covers the path from source to a binary the
user runs: every dependency, every build step, every signing key,
every publication artifact. Most modern compromises do not touch the
target's network or hardware; they flow through a dependency the
target trusts. xz-utils CVE-2024-3094 is the recent canonical example
- a maintainer-level compromise that nearly shipped an SSH backdoor
in major distros. Earlier: event-stream/flatmap-stream (npm,
2018), CodeCov (2021), 3CX (2023), SolarWinds (2020), ua-parser-js
(2021), node-ipc (2022), Ledger Connect Kit (2023), Polyfill.io
(2024), tj-actions/changed-files (2025).

Carbon ships in three places that need integrity: (1) the host
binary, (2) the plugins the user installs, (3) the app code and
assets. Each is its own pipeline.

## Threat model

The attacker is whoever controls a dependency, a maintainer's account,
a CI runner, or a publication server. The asset is the binary and
plugins users run, plus their build environment. The assumption being
attacked is "the registry serves us what the publisher uploaded."

## Why it changes the landscape

Tauri and Electron both inherit the npm/cargo/system-package supply
chain. Neither verifies provenance or builds reproducibly out of the
box. Carbon should because it has the architecture freedom to.

## Implementation in Carbon

### SLSA levels

SLSA (Supply-chain Levels for Software Artifacts) defines four levels.
Aim for SLSA 3 minimum for the Carbon host and reference plugins:

- **L1**: documented build process. Trivial.
- **L2**: hosted build with signed provenance attestation.
- **L3**: hardened, isolated build with non-falsifiable provenance;
  builders cannot influence each other; attestation lists every
  source input.
- **L4**: hermetic, reproducible, two-party reviewed.

GitHub Actions provides SLSA 3 builders out of the box via the
`slsa-framework/slsa-github-generator` action.

### Signing: Sigstore

Every published artifact (host binary, plugin cdylib, app bundle) is
signed with cosign and the signature published to the public Rekor
transparency log. The signing identity is OIDC-bound to a workload
identity (the GitHub Actions workflow) rather than a long-lived key.
This eliminates the "stolen signing key" failure mode.

For airgapped or self-hosted scenarios, Carbon ships a fallback
TUF-rooted signing chain (see `12-update-mechanism.md`) with a
hardware-backed offline root.

### Reproducible builds

Same source -> bit-identical binary. The check that catches a
compromised builder when nothing else does. Requirements:

- `SOURCE_DATE_EPOCH` for embedded timestamps.
- Sorted file ordering in archives.
- Pinned toolchain (rustc version, linker version, sysroot).
- No build-time-randomised symbols; `-C link-args=-Wl,--build-id=none`
  or a deterministic seed.
- Vendored C deps with deterministic configure.

CI runs the build twice on different runners; the diff must be empty.
Public verification: every release tag has a `sha256sum` that any
third party can recompute by running the documented build.

### Dependency hygiene

- **Cargo**: pin every dependency by exact version and content hash.
  `cargo vendor` the whole tree into the repo for releases. Use
  `cargo-deny` to block yanked crates, GPL-incompatible licences,
  unmaintained advisories. Use `cargo-audit` against RustSec daily.
  Forbid `git` and `path` deps in published manifests.
- **npm**: pnpm with `lockfile=true`, `frozen-lockfile` in CI, the
  full integrity hash for every entry. Block postinstall scripts at
  the package-manager level (`ignore-scripts=true`); audit the few
  required ones. Use `socket.dev` or `npm-audit-resolver` to surface
  malicious-package signals.
- **System libs**: vendor and version everything that is not a stable
  OS interface. Skia, FreeType, ICU, libwebp, libpng, libjpeg-turbo,
  HarfBuzz - all pinned, all rebuilt from source by CI.

### Audit gating

A new dependency does not enter `Cargo.toml` or `package.json`
without:

1. A human reviewer signing off on the diff and recording it in a
   `cargo-vet` / `cargo-crev` audit entry.
2. A CI gate that fails the PR if the dependency tree introduces a
   crate the project has not audited.
3. A weekly bot PR that bumps audited crates within their semver
   range; CI re-audits the diff.

`cargo-vet` is the right tool. Mozilla and Google share an
audit pool that Carbon should subscribe to to amortise effort.

### Plugin signing

Every plugin shipped through Carbon's distribution channel is signed
by the publisher with a Sigstore identity bound to a stable URL or a
pinned key. The plugin manifest carries:

- The publisher identity (URL + cert fingerprint or OIDC subject).
- A SHA-256 of the cdylib.
- A Rekor log entry pointing to the signature record.

The host verifies the signature offline (cached Rekor witness data)
and refuses to load on mismatch. Replay attacks (publishing an old
malicious version) are blocked by anti-rollback counters in the
plugin manifest (see `12-update-mechanism.md`).

### Plugin distribution

Two channels:

1. **Bundled**: plugins shipped inside the app bundle. Signed and
   verified at install/update time. App developer is the
   distribution authority.
2. **External**: plugins downloaded at runtime from a registry. Treat
   the registry as a TUF repository: signed metadata roots,
   threshold signing for high-risk roles, snapshot keys rotated
   monthly.

### Asset hash trees

App assets (images, fonts, prebuilt data) are addressed by content.
The Babel pipeline already hashes asset filenames. Extend to a
Merkle tree rooted in the app manifest; the runtime verifies leaves
on use. Detects accidental corruption and a class of attacks where
an attacker mutates an asset post-install.

### TUF for updates

The Update Framework. Five-role key model:

| Role | Job | Threshold | Key location |
|---|---|---|---|
| Root | Root of trust; signs role keys | 3-of-5 | offline HSM |
| Targets | Signs which artifacts are valid | 1-of-2 | online but air-gapped CI |
| Snapshot | Signs current state of targets | 1-of-1 | online |
| Timestamp | Signs freshness | 1-of-1 | online, rotated daily |
| Mirror (optional) | Signs mirror lists | 1-of-1 | online |

Threshold root signing means the loss of a single root key cannot
compromise the system; the attacker needs three. Root keys live in
hardware (YubiHSM, Nitrokey, or AWS CloudHSM) and are rotated
annually.

## Costs

| Investment | Cost | Pays back when |
|---|---|---|
| Sigstore signing | low (minutes per release) | first stolen-key attempt |
| Reproducible builds | medium (CI runner time + initial work) | first builder compromise |
| SLSA L3 attestation | medium (workflow rewrite) | first audit demand |
| TUF for updates | medium-high | first update-channel attack |
| `cargo-vet` audits | high (ongoing reviewer time) | on every PR |
| Vendored deps | medium (repo size, refresh effort) | first registry compromise |

Repo size grows. CI time grows. Reviewer attention is the scarcest
resource; budget it explicitly.

## Failure modes

- The builder's signing OIDC token is exfiltrated in transit; cosign
  with ephemeral keys closes most but not all of this.
- A dependency you audited at version X ships a malicious X+1; a
  human still has to re-audit. Trusted-publisher floors (`cargo-vet`
  exemptions) raise the bar but do not solve it.
- Reproducible-build verifiers do not run; nobody actually checks
  that the published binary matches the public source. Mitigation:
  run the verifier in CI for every release; publish the report.
- TUF metadata expiration outage: timestamp keys expire daily;
  publish from at least two redundant infrastructures.
- Compromised CI runner that signs malicious code with a legitimate
  identity. Mitigation: SLSA L3 attestation, reproducible builds
  cross-checked by a separate runner, ephemeral runners.

## Prior art

- *xz-utils CVE-2024-3094* - the social-engineering compromise.
  Mitigations that would have slowed it: reproducible builds (Tukaani
  was not), audited build-time scripts (the m4 macros were not
  audited), independent maintainership review.
- *npm event-stream* - takeover via maintainer transition. Why audit
  gates exist.
- *SolarWinds Orion* - builder compromise. Why SLSA L3 exists.
- *Sigstore / cosign / Rekor* - production keyless signing
  infrastructure. Used by Kubernetes, Istio, others.
- *TUF* (Cappos et al., 2010) - the spec. Used by Docker Notary v2,
  Datadog, AWS, the Python package index.
- *in-toto* - end-to-end supply chain attestation; complements SLSA.
- *cargo-vet, cargo-crev* - audit-pool models.
- *reprotest, reproducible-builds.org* - the verification tooling.
  Debian's Tails project runs it for every release.
- *Apple notarisation* - centralised signing-and-scan; trades
  decentralisation for guarantees.
- *Microsoft SmartScreen + WinSign* - reputation + signing combined.
  Carbon should be compatible.

## Concrete recommendations

1. Sign every release with cosign + Rekor from day one.
2. Make builds reproducible from day one; it is cheaper to set up
   than to retrofit.
3. Adopt `cargo-vet` for the host crate tree; subscribe to the
   Mozilla/Google audit pool.
4. Operate plugin distribution as a TUF repository; offline root, 3-
   of-5 threshold, hardware-backed root keys.
5. Forbid postinstall scripts in npm dependencies; audit each
   exception explicitly.
