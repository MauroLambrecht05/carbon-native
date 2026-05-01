# 12 - Update Mechanism

## What it is

Updates are the most important security mechanism a desktop app
ships, because every other mechanism becomes moot once a critical
bug is found and not patched. The update channel is also the highest-
value attacker target because compromise = code execution on every
user. The Update Framework (TUF) is the standard answer; this
document specifies how Carbon implements it.

## Threat model

- **Update server compromise**: attacker controls the server that
  serves updates. Goal: ship a malicious binary to every user.
- **Update channel MITM**: see `10-network-security.md`.
- **Rollback**: attacker forces a downgrade to a known-vulnerable
  version. (See also `08-code-signing-and-boot.md`.)
- **Endless data attack**: attacker holds the connection open and
  feeds infinite metadata; client OOMs.
- **Freeze attack**: attacker withholds updates; client never sees
  patches.
- **Stolen signing key**: the long-lived keys, especially the root,
  are exfiltrated.

## Why it changes the landscape

Sparkle (macOS) and squirrel (Electron, Windows) handle the
mechanics of updates; neither implements full TUF. Auto-updaters
have been weaponised before (NotPetya through M.E.Doc, 2017; 3CX
2023). A correct TUF implementation closes most of these.

## Implementation in Carbon

### TUF roles

Five-role model:

| Role | Threshold | Key location | Lifetime |
|---|---|---|---|
| Root | 3 of 5 | offline HSM | 1 year |
| Targets | 1 of 2 | air-gapped CI HSM | 90 days |
| Snapshot | 1 of 1 | online | 7 days |
| Timestamp | 1 of 1 | online | 1 day |
| Mirrors (optional) | 1 of 1 | online | 30 days |

Root keys are hardware-backed (YubiHSM 2 or AWS CloudHSM). Three
trusted humans participate in root signing ceremonies, recorded.

### Metadata fetching order

Standard TUF order:

1. Fetch and verify timestamp.json (signed by timestamp key).
2. If timestamp.snapshot.version > local, fetch snapshot.json.
3. If snapshot lists a newer targets.json, fetch and verify it.
4. If targets lists a newer artifact, fetch and verify it.
5. Verify the artifact hash against targets.

Each step bounds the metadata size (max 50 KB for timestamp,
500 KB for snapshot, 5 MB for targets, ~the binary size for the
artifact). Refuse to read more than the bound.

### Anti-rollback

Every metadata file carries a version number. Refuse to load a
version strictly less than the highest seen, sealed to the OS
keystore.

### Signed deltas

Full binary downloads are wasteful. Sparkle and Chromium use
binary diffs; Carbon should adopt the courgette algorithm
(Chromium's bsdiff variant for executables) or zstd-dictionary
deltas.

The delta is signed under the same targets key as the full binary.
The host applies the delta against the on-disk full binary and
verifies the resulting hash matches the targets metadata - if not,
fall back to the full download.

### Kill-switch / revocation

Targets metadata can list revoked versions. The host refuses to
load any plugin or host binary whose version appears in the
revocation list. Revocation is signed; the targets key is the
authority.

A revoked version cannot be re-validated by an old metadata snapshot
because the timestamp/snapshot anti-rollback prevents downgrade.

### Recovery path

What happens if Carbon's update mechanism cannot reach the server,
the metadata is expired, or the on-disk version is broken:

- Persistent failure: surface in the UI with a recovery URL
  (https://carbon.example/recover). The URL serves a clearly-signed
  recovery installer, separate from the normal update channel, with
  its own key role.
- The recovery installer can replace the metadata root and the
  binary; it cannot bypass the anti-rollback.

### Staged rollouts

New metadata is published with a `staged_rollout` field: 1% of
users, then 10%, then 100%. The host hashes its install id with
the version and rolls out only if its bucket is included. This
catches bad updates before everyone has them.

Roll back the rollout from a percentage to zero; on the next
metadata refresh, hosts that have not yet upgraded will not. Hosts
that already applied need a new "fix-forward" or revocation entry.

### Background updater

Updates download in the background with low-priority I/O. Apply on
next launch (or with user consent for immediate apply + restart).
Never download from a network the user has not granted; respect
metered-network OS hints.

### Build provenance binding

Every artifact carries the SLSA L3 provenance attestation produced
at build time (see `04-supply-chain.md`). The targets metadata
references the attestation. Updaters verify the attestation against
the build identity (e.g. a particular GitHub Actions workflow).

### Offline updates

Enterprise scenarios sometimes need offline updates. Ship a
`carbon update apply <bundle>` CLI that takes a TUF-signed bundle on
removable media; verify metadata, anti-rollback, attestation; apply.

### Update of the updater

The updater is itself a binary. Self-update is a known disaster
class (auto-update bugs that brick the auto-updater). Carbon should:

- Treat the updater as a separate signed binary (carbon-updater).
- Have the host invoke it; have the updater not depend on the host.
- Stage the new updater alongside the old one; only switch after
  validating it can self-test.

### Pinning the update server

The update server domain is pinned (cert pin + a fixed URL). If
the pin needs to rotate, do it in metadata with backup pins (see
`10`).

## Costs

- Operational: TUF infrastructure (key ceremonies, HSMs, signing
  workflow) is real ongoing work. Budget for a security operations
  practice.
- Per-update: small (sigverify, binary diff). Background.
- UX: occasional restart prompts; staged rollouts hide regressions
  but slow patch propagation.

## Failure modes

- A mistakenly published bad update reaches 100% before staged
  rollout catches it. Mitigation: staged rollout with automated
  health metrics; fast revoke + fix-forward.
- Timestamp key is held online and stolen. Mitigation: timestamp
  alone cannot ship malicious binaries (it does not sign targets);
  attacker can only freeze. Detected by snapshot version stagnation;
  mitigated by alerting on anomalous timestamp signatures.
- Targets key stolen. Mitigation: 1 of 2 threshold + offline HSM +
  short lifetime + automated rotation. The attacker needs the second
  signer too.
- Root key compromise. Three-of-five threshold; root rotation
  ceremony documented; offline HSMs in different physical locations.
- Network attacker holds metadata fetch open forever. Mitigation:
  bounded read sizes + fetch timeouts + retry budget.
- User removes update permission and never updates. Mitigation:
  surface the security implication; refuse to talk to old API
  versions if support window expired.

## Prior art

- *TUF* (Cappos et al., 2010, NDSS) - the spec. Production users
  include Datadog, Docker, Bottlerocket, AWS, the Python Package
  Index, RubyGems.
- *in-toto* - end-to-end provenance; complements TUF.
- *Sparkle (macOS)* - widely used auto-updater; lacks TUF guarantees
  but has a long track record. CVE-2014-3535 (impersonation) is
  cautionary.
- *Squirrel.Windows / squirrel.mac* - Electron's updater; same
  shape as Sparkle.
- *Chromium auto-update + Omaha* - the canonical large-scale
  auto-updater; staged rollout, percentage cohorts, CRX3 signing.
- *Windows Update + WSUS* - enterprise model; relevant for the
  offline case.
- *Apple Software Update* - notarisation + transparency.
- *Google Play AAB* + Play Integrity - mobile reference.
- *3CX 2023, NotPetya 2017* - what happens when the update channel
  is the attack vector.
- *Bottlerocket* - production TUF in Linux distribution.

## Concrete recommendations

1. Operate the update channel as a TUF repository with the role
   table above; offline root, hardware-backed.
2. Bind every artifact to a SLSA L3 attestation that the updater
   verifies.
3. Anti-rollback counters per artifact, sealed to OS keystore.
4. Staged rollouts gated by health metrics; capacity to revoke and
   fix-forward.
5. Separate the updater binary from the host; sign and self-test
   the updater before apply.
