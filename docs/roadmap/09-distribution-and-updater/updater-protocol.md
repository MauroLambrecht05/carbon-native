# Choice: which updater protocol shape do we commit to?

This is the second load-bearing CHOICE in this epic. The first was `installer-formats.md` (which OS installer formats); this one is "what protocol does the running kernel speak to its update server, and what cryptographic posture does that protocol take?" The answer cascades into how much operational practice we have to invest in (key ceremonies, HSM rotation, signing roles), how much code lives in `carbon-mini` (the in-binary updater client), how much trust an enterprise customer has to put in a single signing key, and whether we can credibly sell carbon-native to any organisation that has a security review process.

There are two real options on the table. One is what Tauri 2 does today — a single ed25519 keypair, a JSON manifest signed by the private key, the public key embedded at build time, the running app verifying both the manifest signature and the artifact signature before applying any update. Simple, correct for one team's threat model, immediately interoperable with Tauri tooling. The other is **TUF — The Update Framework** — a five-role offline-root metadata system originally designed by the same researchers who designed the Tor update mechanism, used in production by Docker, Datadog, Bottlerocket, AWS, the Python Package Index, and RubyGems. Fundamentally different threat model: TUF assumes the signing infrastructure itself is partially compromisable and uses role separation, threshold signing, and short-lived metadata to bound the blast radius. Multi-year operational practice. We do not pre-decide, but we lay out the tradeoffs.

The synthesis archive (`_archive/00-triage-synthesis.md§2.6`) has already made a working call on this — Tauri-shape ed25519 + signed manifest + A/B partition for v1, full TUF deferred to v3+ if enterprise demands, Sigstore Rekor as a v2 transparency option. That call is in the document because every triaging agent landed on it independently. This file restates the call as a choice for you to confirm or revise; the recommendation is in there but the decision is yours.

## What an updater protocol actually does

Strip away the cryptographic vocabulary and an updater protocol does five things:

1. **Locates the update channel.** A URL the running kernel knows about, hard-coded at build time or read from configuration.
2. **Fetches a manifest.** A small file (JSON, in our case) that says "here's the current version, here's the URL of the binary, here's the signature of the binary, here are the platforms supported, here are any conditions (min version, channel, rollout percentage)."
3. **Verifies the manifest.** The manifest itself is signed; the running kernel checks the signature against a public key embedded in the kernel binary. If the signature doesn't verify, refuse to act.
4. **Fetches the artifact.** The binary referenced in the manifest, downloaded from the URL the manifest specified.
5. **Verifies the artifact and applies it.** The artifact's signature is in the manifest; the running kernel checks the artifact bytes against that signature; if it verifies, the kernel performs an OS-specific atomic swap (`MoveFileEx` on Windows, `NSFileCoordinator` on macOS, `execve` self-replacement on Linux AppImage) and the next launch runs the new version.

The choice is not really "what protocol" but "what threat model does the protocol cover." A simple correct ed25519 protocol covers most threats most organisations need to cover. TUF covers strictly more threats — specifically the ones that arise when the signing infrastructure itself is partially compromised. The cost of the difference is operational: TUF has key ceremonies, role-based signing, short-lived metadata, and explicit anti-rollback machinery. Tauri-shape ed25519 has "the developer keeps a private key safe."

## Option A: Tauri-shape ed25519 + signed manifest

This is the recommended path for v1 per the archive, and it's what every comparable framework in our weight class actually does.

**The shape.** A single ed25519 keypair. The private key lives in cloud HSM (per `code-signing-cloud-hsm.md`'s `signCommand` passthrough); the public key is embedded in the kernel binary at build time as a constant. A JSON manifest at a well-known URL (`https://updates.example.com/latest-stable.json`, parameterised per channel) contains the version, per-platform artifact URLs, and ed25519 signatures. The manifest itself is signed; the artifacts are independently signed. Format is **interop-compatible with minisign** (the open-source minisign tool, version 0.9+) so anyone with `minisign(1)` installed can verify a carbon-native artifact using a generic tool — and importantly, the same shape Tauri 2 uses, so apps migrating between frameworks have a familiar key format.

The manifest schema (cribbed from `carbon-ideas/production/runtime-v1/03-publish-and-updater.md`):

```json
{
  "version": "1.2.3",
  "pub_date": "2026-04-29T10:30:00Z",
  "notes": "Bug fixes and performance improvements.",
  "channel": "stable",
  "min_version": "1.0.0",
  "rollout": 100,
  "keyring": {
    "primary": "MCowBQYDK2VwAyEA...",
    "secondary": null,
    "validity_window_days": 365
  },
  "platforms": {
    "windows-x86_64": {
      "signature": "RWQf6LR...base64...",
      "url": "https://updates.example.com/myapp/1.2.3/myapp-1.2.3-x86_64.zip",
      "sha256": "a3f9c1b2..."
    },
    "darwin-aarch64": { "signature": "...", "url": "...", "sha256": "..." },
    "darwin-x86_64": { "signature": "...", "url": "...", "sha256": "..." },
    "linux-x86_64": { "signature": "...", "url": "...", "sha256": "..." }
  }
}
```

The `keyring` field is for rotation (`channels-and-rollouts.md`); the `min_version` field gates intermediate-hop requirements (an older client can't skip from 0.9 to 1.2 if the manifest declares min_version=1.0); the `rollout` field gates percentage-based staging.

**What this buys.**

- **Simplicity.** One key, one manifest, one signature, one verifier. The whole pipeline fits in a few hundred lines of Rust in `carbon-mini`. The CLI side is a few hundred lines of TS or Rust depending on the language choice in `01-cli/`.
- **Direct interop with Tauri tooling.** A developer migrating from Tauri 2 can carry over their existing minisign-format keys; the manifest schema differs in details but is morally identical; existing CI workflows transfer with small edits. This is genuinely valuable — Tauri is the closest-comp framework, and migration friction is real.
- **No new operational practice.** The signing key sits in cloud HSM; signing is a CI step that runs `azuresigntool` or equivalent; no key ceremonies, no role separation, no time-bounded metadata. A two-person team can run this without dedicating headcount to it.
- **Forward-compatible to richer schemes.** The manifest format is JSON; adding fields (Rekor transparency-log entry, SLSA provenance attestation, multi-sig keyring) is additive. Moving from this to TUF-shape is more work than adding fields, but the conceptual pieces (versioning, anti-rollback, signed artifacts) translate.
- **Already-committed-to format.** Per the archive, Tauri-shape is the v1 commitment. Picking this option is "what the team has already designed around."

**What this costs.**

- **A leaked private key compromises the entire update channel.** If the cloud HSM is breached or if a CI runner with HSM access is compromised, the attacker can produce manifests signed by the legitimate key. There is no role separation that bounds the blast radius. Mitigation: cloud HSM access controls, audit logs, key-rotation runbook (manifest cross-signing in `channels-and-rollouts.md`).
- **No transparency log.** A manifest that's signed by the legitimate key is accepted by clients regardless of whether anyone else has seen the signature. An attacker with key access can ship a malicious manifest to a single targeted user without anyone noticing. Mitigation in v2: Sigstore Rekor as a public append-only log of every published signature; clients check the Rekor entry before accepting a manifest. Not v1 scope.
- **Anti-rollback is application-level, not protocol-level.** The running kernel must remember "the highest version I've seen" and refuse to install lower versions. This is straightforward but it lives in `carbon-mini`'s code, not in the protocol. A bug in the anti-rollback code lets an attacker downgrade to a known-vulnerable version. Mitigation: the anti-rollback counter is sealed to OS keystore (DPAPI on Windows, Keychain on macOS, secret-service on Linux) per `04-security-and-capabilities/`; the kernel won't accept a version lower than the sealed counter.
- **Doesn't satisfy enterprise security reviews that ask for TUF.** A subset of large customers explicitly require TUF for software updates. We can't sell to them at v1. The argument is: those customers don't exist for carbon-native at v1 (we have no customers at v1), and by v3 if they do exist we revisit.

**What comparable projects do.**

- **Tauri 2**: this exact shape. Single ed25519 key, minisign-format signatures, JSON manifest, percentage rollouts via `rollout` field. Ships in production.
- **Sparkle (macOS, since the early 2000s)**: similar shape. ed25519 + Apple Developer ID. The Sparkle project had a CVE in 2014 (CVE-2014-3535, signature-impersonation via TLS-MITM on `http://` update URLs); the lesson is "always use HTTPS for the manifest URL," which we do. Sparkle is macOS-only and we don't use it directly, but the protocol shape we're describing matches Sparkle's modern guidance.
- **Squirrel.Windows / Squirrel.Mac (Electron's original updater)**: similar shape but project is dead. Not adopted; cited only because the Tauri-reference docs mention it as a cautionary tale.
- **Chromium's auto-update (Omaha)**: vastly more sophisticated than what we're describing — staged rollouts with health metrics, percentage cohorts, CRX3 signing, omaha-server infrastructure. Not in our weight class; carbon-native is one team, not Google's update infrastructure division.
- **AppImage zsync delta updates**: a separate mechanism for Linux AppImage. Compatible with this protocol — the manifest points at `.zsync` URLs alongside full artifacts; the AppImage updater applies binary deltas; the resulting binary's hash is verified against the manifest. We adopt zsync as the AppImage-specific delta format on Linux when relevant.
- **Microsoft's signtool / Authenticode for Windows install verification**: orthogonal to our updater protocol. Authenticode is the OS code signature (level 2 in `code-signing-cloud-hsm.md`); the updater manifest signature is independent (level 3). Both apply.
- **Apple's notarytool**: orthogonal. Notarization is for the install-time check; updater manifest is independent.

**Effort to ship.** Roughly 4–5 weeks for the in-kernel client (manifest fetch, signature verify, artifact download, OS-specific swap, anti-rollback persistence) plus roughly 2 weeks for the CLI side (`carbon publish app` integration with manifest generation and upload). The format is well-trodden; the tooling exists; the implementation risk is low.

## Option B: full TUF

The Update Framework. Designed to handle the case where parts of the signing infrastructure are compromised. Operationally heavyweight.

**The shape.** Five distinct keys, each with a specific role:

- **Root** (3-of-5 threshold, offline HSM, lifetime ~1 year). The root metadata file delegates trust to the other four roles. Root rotation requires a ceremony with multiple signers in physically separated locations.
- **Targets** (1-of-2 threshold, air-gapped CI HSM, lifetime ~90 days). The targets metadata lists the actual artifacts: their hashes, their lengths, and which keys can sign them.
- **Snapshot** (1-of-1 threshold, online, lifetime ~7 days). The snapshot metadata pins the current version of the targets metadata to prevent rollback to an old targets file.
- **Timestamp** (1-of-1 threshold, online, lifetime ~1 day). The timestamp metadata is refreshed daily and pins the current snapshot version. This bounds how far back an attacker can replay old metadata — at most 1 day.
- **Mirrors** (optional, 1-of-1 threshold, online, lifetime ~30 days). For multi-mirror deployments.

The client fetches metadata in a specific order — timestamp first, then snapshot, then targets, then artifact — and at each step checks bounded sizes (max 50 KB for timestamp, 500 KB for snapshot, 5 MB for targets, the binary size for the artifact) to prevent endless-data attacks. Anti-rollback is protocol-level: each metadata file carries a version number, and the client refuses to load a version less than the highest seen, sealed to the OS keystore.

This is the shape that Bottlerocket (AWS's Linux OS for containers) ships in production, that PyPI uses, that Docker Notary uses. The full spec is `carbon-ideas/features/security/12-update-mechanism.md` plus the upstream TUF documentation.

**What this buys.**

- **Bounded blast radius from key compromise.** A compromised timestamp key can only freeze updates (deny new versions) — it cannot ship malicious binaries because it doesn't sign artifacts. A compromised targets key can ship malicious binaries but only for the targets-key validity window (~90 days), and the threshold means an attacker needs two key-holders, not one. A compromised snapshot key can rewrite metadata version numbers but not artifact contents. Defense-in-depth at the protocol level.
- **Strong anti-rollback.** Built into the protocol. Every metadata file is monotonic; clients refuse to load lower versions. An attacker who replays old metadata (because they want users to install an old vulnerable version) is bounded by the timestamp key's daily refresh — at most 1 day of replayability.
- **Anti-freeze defense.** The timestamp key's daily refresh is intentional: a network attacker who blocks update fetches forever causes the client to detect "the timestamp is stale by more than 1 day" and surface the freeze condition. The user sees "updates have been blocked for too long; please check your network."
- **SLSA provenance binding.** Each artifact carries a SLSA L3 provenance attestation (a signed record of "this binary was built by this CI workflow at this commit hash"); the targets metadata references the attestation; the client verifies the attestation matches the build identity. This closes a class of supply-chain attacks where the build infrastructure itself is compromised.
- **Recovery path.** If the metadata is wedged or the on-disk version is broken, a separate recovery URL serves a clearly-signed recovery installer with its own key role. The recovery installer can replace metadata root and binary but cannot bypass anti-rollback. Documented runbook.
- **Interoperability with the existing TUF ecosystem.** Tools like `notary`, `tuf` (the reference implementation), and `python-tuf` all speak this protocol. Customers who already invest in TUF infrastructure can reuse their tooling.

**What this costs.**

- **Operational practice unto itself.** Key ceremonies for root rotation. HSM management for each role. Daily timestamp signing in CI. Threshold-signing workflows (targets requires 2-of-2 humans coordinating). Three trusted humans participating in root signing ceremonies, recorded. This is a security-operations practice — not a feature you ship, but a discipline you maintain.
- **5+ key roles to manage.** Each with its own HSM, its own lifetime, its own rotation policy. The matrix of "who can sign what when" is non-trivial.
- **Air-gapped CI HSM for targets.** The targets key isn't in standard cloud HSM (Azure Key Vault, etc.) because those are online by default. You need either a self-hosted YubiHSM 2 with manual signing workflow, or AWS CloudHSM with strict access controls, or a similar air-gapped setup. This is genuinely expensive (hardware cost plus operational time).
- **Larger client implementation.** TUF clients are 1500–3000 lines of Rust depending on which features you include. The protocol has many edge cases (key threshold violations, rollback detection, mirror failover, recovery flow); each one is a place to get a CVE. The python-tuf reference implementation is a useful crib but it's still a substantial chunk of `carbon-mini` to maintain.
- **Three-of-five threshold means three trusted humans.** For carbon-native at v1, there is *no* set of three trusted humans across the project. The team is one person plus collaborators. Setting up the threshold infrastructure for a team that doesn't have that many trusted-key-holders is theatre — you'd be putting all five keys on the same laptop, which defeats the purpose.
- **Operational cost is unavoidable.** You can't "ship TUF and use it lightly"; either you run the ceremonies and maintain the practice, or the protocol's guarantees evaporate. Half-implemented TUF (single key, online, no ceremonies) is just regular ed25519 with extra ritual.

**What comparable projects do.**

- **Bottlerocket**: full TUF in production, runs the practice, has the team for it. AWS-scale operation.
- **PyPI** (Python Package Index): ships TUF (PEP 458). Took years of operational work to get there.
- **RubyGems**: similar, ongoing.
- **Docker Notary**: TUF-shaped, used for image signing.
- **Datadog Agent updates**: TUF-shaped.
- **Tor Project**: original TUF use case.
- **Tauri**: explicitly does not ship TUF. Their threat model is "single-team app developers" and ed25519 covers it.
- **Sparkle, Squirrel, AppImage updaters**: none of them ship TUF.
- **Chromium / Omaha**: not TUF, has its own multi-key mechanism with similar role-separation properties at Google's scale.

The pattern: TUF is what large-org infrastructure projects ship. Single-team app frameworks ship simpler ed25519. Carbon-native is an app framework, not infrastructure-for-infrastructure-projects.

**Effort to ship.** The full TUF infrastructure: 12–16 weeks just for the in-kernel client, plus indefinite ongoing operational cost (key ceremonies, HSM management, role rotation). Plus the team to operate it. Not a v1 deliverable in any realistic timeline.

## Option C: hybrid (Tauri-shape today, Sigstore Rekor in v2, TUF only if enterprise asks at v3+)

The path the archive recommends, and the path most analogously-positioned projects have taken.

**v1.0**: Option A. Single ed25519 key, signed JSON manifest, embedded public key, A/B rollback (`ab-rollback.md`), anti-rollback counter sealed to OS keystore, percentage rollouts (`channels-and-rollouts.md`), key rotation via manifest keyring (`channels-and-rollouts.md`).

**v2**: Add Sigstore Rekor as a transparency log. Rekor is an append-only Merkle-tree log of signed artifacts; every published manifest gets a Rekor entry with a public proof. Clients can optionally verify the Rekor entry before accepting a manifest, which means a key compromise plus a targeted-user attack is detectable — the attacker has to either skip the Rekor entry (clients reject) or include it (the attack is publicly logged and observable). This is a meaningful security upgrade over Option A without the operational cost of full TUF. The cost is one more network round-trip per update check (to a Rekor instance — the public Sigstore instance is free) and a few hundred lines of additional client code. Per `carbon-ideas/features/architecture/15§D-142`, this is the "ed25519 + Sigstore Rekor optional but recommended" verdict.

**v3+ if enterprise asks**: Migrate to full TUF. The hybrid path's value is that the Tauri-shape v1 protocol forward-translates to TUF: anti-rollback counters become TUF-version-monotonicity, the manifest becomes TUF targets metadata, the ed25519 keypair becomes the TUF targets role with additional roles layered on. We do not pre-architect for TUF, but we don't pre-architect *against* it either.

This is the pragmatic call: ship the simpler thing now, layer real defense-in-depth (Rekor) at v2 when there's evidence of need, defer the operationally-heavy thing until customer demand justifies the operational practice.

## Comparison table

| Dimension | A: Tauri-shape ed25519 | B: full TUF | C: hybrid (recommended) |
|---|---|---|---|
| In-kernel client size | ~500 lines Rust | ~2500 lines Rust | ~500 lines v1, +Rekor in v2 |
| Number of keys | 1 | 5+ | 1 (v1), 1+Rekor (v2) |
| Operational practice | cloud HSM access controls | role-based key ceremonies | cloud HSM v1, Rekor public infra v2 |
| Resists single-key compromise | no | yes (bounded by role) | partial v1, partial+detection v2 |
| Anti-rollback | application-level (sealed counter) | protocol-level | application-level v1, protocol-level if v3 |
| Anti-freeze | client-side timeout only | protocol-level (timestamp lifetime) | client-side v1, protocol-level if v3 |
| Transparency / public log | none | none (TUF is private metadata) | Rekor at v2 |
| Tauri tool interop | direct | none (different protocol) | direct v1 |
| Effort to ship from current state | 4–5 weeks | 12–16 weeks + ongoing ops | 4–5 weeks v1, 4 more for Rekor v2 |
| Risk profile | low | high (ops complexity) | low |
| Threat model fit (single-team, ~no enterprise) | excellent | overkill | excellent |
| Threat model fit (large-team, enterprise + nation-state) | inadequate | excellent | adequate |

## What the question really is

Same shape as the analogous CLI question: **do you want full TUF and are you willing to spend the operational practice required to actually run it?**

If the answer is "yes, we're going to invest in security operations as a first-class discipline, we have headcount for the practice": Option B. Highest security, highest cost.

If the answer is "no, single team, we'll secure the cloud HSM well and that's our threat model": Option A. Cheapest correct thing.

If the answer is "Option A now, with a credible v2/v3 path that doesn't paint us into a corner if we need to grow into TUF later": Option C. Recommended; matches the archive's call.

There's no Option D where we ship TUF half-heartedly. Either commit to the practice or don't.

## Prior-art summary by precedent

- **Want to match Tauri 2 / Sparkle modern / AppImage**: Option A.
- **Want to match Bottlerocket / PyPI / Datadog**: Option B.
- **Want to match what most credible-but-not-infrastructure projects do**: Option C (the hybrid).

## My recommendation if you want one

You said don't choose for you. The archive already chose Option C and the reasoning in `_archive/00-triage-synthesis.md§2.6` is sound: TUF is multi-year operational practice, carbon-native at v1 is one team, the Tauri-shape protocol covers the threat model we actually have, Rekor at v2 covers the transparency gap when there's evidence of need, full TUF at v3+ is the migration target if enterprise customers materialise.

I'd go further and say: even if you have a strong opinion that TUF is the right end state, *don't ship it at v1*. The risk isn't that the protocol is wrong; the risk is that the operational practice doesn't exist. A TUF-shape client running against a single-key-on-laptop signing setup is worse than ed25519 because it gives a false sense of security — users think they're getting role-separated bounded-blast-radius protection when they're getting one key with extra ritual. Ship the simpler honest thing.

When you've decided, tell me Option A, B, or C, and I'll write the consequences across `code-signing-cloud-hsm.md` (which signing tools), `ab-rollback.md` (anti-rollback persistence layer), and `channels-and-rollouts.md` (key rotation mechanism).

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. **Manifest URL shape.** Is it `https://updates.example.com/latest-stable.json` (channel-as-filename) or `https://updates.example.com/{channel}/latest.json` (channel-as-path-segment)? Tauri 2 uses the latter via templated URLs (`{{target}}`, `{{arch}}`, `{{current_version}}`); we adopt the same template language for compatibility. Detailed in `channels-and-rollouts.md`.
2. **HTTPS vs HTTP for the manifest URL.** HTTPS is mandatory. HTTP is not an option. The Sparkle CVE-2014-3535 was exactly "manifest fetched over HTTP"; we don't repeat it. `dangerousInsecureTransportProtocol: false` in Tauri's config; we reject the option's existence.
3. **Cert pinning for the manifest endpoint.** Optional v1, recommended v2. Cert pinning prevents a compromised CA from MITM-ing the manifest fetch; the cost is rotation friction (a cert change on the update server requires a kernel update first). Per `carbon-ideas/features/security/10-network-security.md`, cert pinning with backup pins is the right shape.
4. **What does "no update available" look like?** Per Tauri 2, an HTTP 404 or 204 from the manifest URL means "no update available." We adopt the same convention. The kernel doesn't error; it just polls again later.
5. **How often does the kernel poll?** Per `ab-rollback.md`, the running kernel polls on first launch per session, with a configurable minimum interval (default: once per 24 hours). User can opt out via app settings.
6. **Does the kernel verify the artifact's `sha256` separately from the ed25519 signature?** Yes — the manifest contains both, and the kernel verifies both before applying. The ed25519 signature is the authoritative one (it requires the private key to forge); the sha256 is a defense-in-depth integrity check that catches truncated downloads, transmission errors, and a class of manifest-mismatch bugs.
7. **What happens on signature failure?** Refuse to apply the update. Log the failure (per `01-cli/error-ux.md` structured-error format). Surface to the user via an in-app notification. The kernel keeps running the current version; no fallback to "install anyway."
8. **Where does the embedded public key go?** As a constant in `carbon-mini` at compile time, picked up from `carbon.toml [updater] pubkey = "..."`. The build pipeline embeds it; the runtime uses it. Rotation requires a kernel rebuild and re-release — except when using the keyring rotation path in `channels-and-rollouts.md`, which lets a manifest declare a new key cross-signed by the old one, allowing rotation without rebuild.
