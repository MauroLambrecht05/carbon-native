# 21 - Threat Models

## What it is

A threat model is an explicit statement of "who is the attacker, what
do they have, what do they want, and what do we promise to protect."
Without one, a security discussion drifts: a defender argues a
mitigation is necessary because of attacker A while a critic responds
that it doesn't help against attacker B. Both can be right.

This document enumerates eight specific attacker classes against
Carbon, each as a self-contained model. The format is roughly STRIDE
plus capabilities and motivations. The goal is that any future
security review can pick a row from `defense-in-depth.md` and check it
against the corresponding attacker here.

## Format

Each section follows:

- **Capabilities**: what the attacker can do at the start
- **Motivations**: why they are attacking
- **Assets at risk**: what they want to reach
- **Attack surface**: where they can reach into Carbon
- **Primary mitigations**: the load-bearing defences
- **Residual risk**: what still hurts if they succeed
- **Out of scope**: explicitly not addressed
- **Detection**: how we know it happened

## A1: Malicious plugin author

### Capabilities

- Can publish a plugin to the Carbon plugin marketplace, or distribute
  via side-loading.
- Can sign their own plugins with a developer certificate.
- Can ship updates to plugins they previously published.
- Cannot mint a Carbon-team signature.

### Motivations

- Steal data the host has access to.
- Use the user's machine for cryptomining, DDoS, ad fraud.
- Pivot into the user's network or accounts.
- Harvest credentials for sale.

### Assets at risk

- User files within scopes the host has granted to the plugin.
- Network destinations the plugin can reach.
- OS keystore items the plugin holds capabilities for.
- The user's reputation (if the plugin sends spam from their account).

### Attack surface

- Plugin code itself (cdylib).
- Plugin-host IPC channel.
- Any in-process tier privileges (rare; only for system plugins).
- The plugin's manifest claims (which the user agrees to at install).

### Primary mitigations

1. Plugin runs out-of-process by default.
2. Capability-typed manifest with diff-on-update.
3. Sandbox profile (seccomp / AppContainer / sandbox-init) blocking
   broad classes of syscalls.
4. Per-plugin chroot/jail filesystem view.
5. Network egress allowlist.
6. Capability-mediated keystore access requiring user consent.

### Residual risk

A plugin that the user has explicitly granted broad capabilities to
can do whatever those capabilities allow. The mitigation is honest
disclosure at install, not technical containment. The user is the
last line of defence; Carbon's job is to not lie to them about what a
plugin can do.

### Out of scope

- Plugin DoS (filling the disk, hanging the host) — handled separately
  by quotas and watchdogs, not by this threat model.
- Plugin author identity verification — that's a marketplace policy
  question, not a runtime security question.

### Detection

- Anomalous capability requests in the manifest diff.
- Anomalous outbound network calls (IDS in the host, sample-and-flag).
- User reports plus VirusTotal reputation feeds.

## A2: Malicious dependency in the supply chain

### Capabilities

- Compromised npm/cargo/git dep transitive to Carbon.
- Code runs at build time (postinstall, build.rs, proc-macro) and
  potentially at app run time (if it lands in the JS realm).
- Has whatever privileges the build machine and the app realm grant.

### Motivations

- Same as A1 plus: pivot to the developer's machine, plant backdoors
  for downstream supply-chain attacks.

### Assets at risk

- Build artefacts (can sign with the build machine's transient keys
  if any).
- Source code on the build machine.
- Developer credentials present in the build environment.
- The app realm at run time.

### Attack surface

- `Cargo.toml` and `package.json` resolution.
- Build scripts (proc-macros, build.rs, postinstall hooks).
- Runtime imports in the JS realm.

### Primary mitigations

1. `cargo deny advisories` and `cargo audit` in CI; fail the build.
2. Lockfile hash-pinning (Cargo.lock SHA256 audit).
3. Vendoring policy: critical deps pinned and source-reviewed.
4. Build runs on ephemeral, networkless CI runners.
5. Signing keys not present on build machines.
6. Reproducible builds + transparency log.
7. Capability lockfile in the JS realm — even if the dep runs, it
   cannot exfiltrate without a `net` capability.

### Residual risk

A skilled attacker can hide a backdoor that survives review (xz did
this in 2024 with eight months of patient social engineering). The
defence is reproducibility and a published verification process so the
public can detect divergence from the source tree.

### Out of scope

- Typosquatting prevention — registry policy, not runtime.
- Dep abandonment — operational hygiene.

### Detection

- Hash mismatch in CI between `cargo vendor --locked` snapshots.
- Unexpected build-time network calls (CI runners deny egress except
  to allowlisted registries).
- Sigstore Rekor monitor flags publication of binaries the public
  cannot reproduce.

## A3: Compromised update server / CDN

### Capabilities

- Full control of the HTTP server serving updates.
- Can see all update traffic.
- Can serve arbitrary bytes to any client.

### Motivations

- Push a malicious binary to all users.
- Push a downgrade to a known-vulnerable version.
- Selectively target subsets of users (geo, device class).

### Assets at risk

- Every Carbon installation.

### Attack surface

- The HTTPS endpoint and the bytes it serves.

### Primary mitigations

1. TUF metadata with offline root signed by threshold-of-N keys held
   in different jurisdictions.
2. Anti-rollback counter persisted in TPM/SE.
3. Cert pinning to operator certs (not OS root store).
4. Reproducible builds + Sigstore Rekor transparency.
5. Targeted-update protections (TUF role separation: targets, snapshot,
   timestamp).

### Residual risk

A targeted update attack against a small subset of users (TUF mitigates
this with the snapshot role and consistent snapshots, but a clever
operator-side compromise can still narrow). Detection by
transparency-log monitors is the backstop.

### Out of scope

- Denial of service (just stop serving updates) — operational, not
  security.

### Detection

- TUF clients report metadata version skew.
- Transparency monitors compare published artefact hashes to expected.
- Anomaly detection on update download patterns (per-region).

## A4: Local user trying to extract secrets

### Capabilities

- Has user-level access to the device.
- Can run arbitrary tools, attach debuggers, read files in their HOME.
- Cannot escalate to root without a separate exploit.

### Motivations

- Extract embedded license keys.
- Bypass paid features.
- Extract API keys baked into the app.

### Assets at risk

- Anything the developer mistakenly thought was hidden inside the
  binary.

### Attack surface

- The binary on disk, every byte of it.
- The bytecode artefacts.
- The plugin dylibs.
- Process memory while the app runs.

### Primary mitigations

1. *Don't store secrets on the client.* Architectural mitigation; the
   only durable one.
2. Use the OS keystore for any secret that must exist client-side.
3. Hardware-backed attestation for secrets that must come from a
   server (the server checks attestation before releasing).

### Residual risk

If the client must perform some work locally, the secret exists in RAM
at some point and a determined local attacker can reach it. This is
the universe; do not promise more.

### Out of scope

- DRM. If your business model depends on local DRM you have already
  lost; budget accordingly.
- Anti-debug. Theatre. Don't bother.

### Detection

- Not generally possible; the local attacker can suppress alerts.
  Server-side telemetry of anomalous license usage (e.g., a single
  license key reaching from many IPs) is the practical signal.

## A5: Malicious app developer (someone using Carbon to build apps)

### Capabilities

- Can build arbitrary Carbon apps.
- Distributes through any channel they choose.
- Sees the full Carbon API surface.

### Motivations

- Same as A1 (steal user data, run cryptominers, etc.) but with the
  user's deeper trust because the *app* is what the user installed.

### Assets at risk

- Anything within the app's declared capability set.
- Other apps' data only if a Carbon-level escape exists.

### Attack surface

- The app's capability manifest (which the user signs off on at
  install).
- The Carbon runtime itself (looking for escapes).
- The OS sandbox boundary.

### Primary mitigations

1. Per-app sandbox at the OS level (App Sandbox / AppContainer /
   bubblewrap).
2. Capability manifest is a hard runtime contract.
3. The Carbon runtime is itself security-reviewed and minimised.
4. No undocumented Carbon APIs with effects beyond declared
   capabilities.

### Residual risk

The user agreed to the capabilities at install. Within those, harm is
possible. The mitigation is honest manifests and clear consent UI.

### Out of scope

- Marketplace policy.
- Identity verification of the developer.

### Detection

- Static analysis at marketplace submission time.
- User reports.
- Outbound network signatures matching known badness.

## A6: Stolen device

### Capabilities

- Physical possession of the device, indefinite time.
- Can boot from external media, attempt password guessing, run
  forensics tools.
- Cannot crack good cryptography by brute force.

### Motivations

- Identity theft, account takeover, ransomware.
- Sale of device.

### Assets at risk

- All on-disk data.
- All keystore items not requiring re-authentication.
- Browser cookies, session tokens, API keys.

### Primary mitigations

1. Full-disk encryption (assumed; recommend in install docs).
2. OS keystore items configured with `WhenUnlocked...` accessibility,
   forcing login.
3. Sensitive items with biometric-bound access control (`biometryAny`
   on macOS, BiometricPrompt on Android).
4. No "remember me" tokens with long lifetime; refresh-token rotation.
5. Carbon's bytecode and assets unencrypted (low-value); secrets in
   keystore.

### Residual risk

If FDE is not enabled, all bets are off. Detect that condition at
startup and warn the user; refuse to store high-value secrets if FDE
is off.

### Out of scope

- Device-tracking and remote-wipe — handled by MDM, not Carbon.

### Detection

- Server-side: anomalous login from unusual location.
- Client-side: not applicable post-theft.

## A7: Network-position attacker

### Capabilities

- Can read, modify, drop, replay packets on the user's network.
- May have a CA in the OS trust store (rogue/compromised).
- May have DNS authority.

### Motivations

- MitM the user's traffic.
- Inject malicious updates.
- Steal credentials.
- Track the user's behaviour.

### Assets at risk

- All network communications.
- Update artefacts (mitigated by signing).
- Bearer tokens in transit (mitigated by TLS).

### Primary mitigations

1. TLS 1.3 minimum; no older versions accepted.
2. Cert pinning for operator endpoints (not OS root store).
3. Content signing for updates and bytecode.
4. DoH/DoT for sensitive DNS lookups.
5. 0-RTT disabled for non-idempotent requests.
6. HSTS preload for any operator domains used.

### Residual risk

Encrypted but observable metadata: timing, packet sizes, destination
IPs. ECH (Encrypted Client Hello) closes some of this; not all servers
support it yet. For high-anonymity threat models, use a tunneling
overlay; Carbon's defaults are not Tor.

### Out of scope

- Anonymity from the operator.
- Hiding existence of the connection.

### Detection

- Pin failures logged to the user.
- Client reports of cert errors aggregated server-side reveal coordinated
  MitM.

## A8: Compromised build machine

### Capabilities

- Full control of the CI runner producing Carbon releases.
- Can modify build inputs after lockfile resolution.
- Cannot reach the offline signing keys.

### Motivations

- Inject backdoor into Carbon binary distributed to all users.

### Assets at risk

- Every downstream Carbon installation.

### Attack surface

- The build process: rustc invocation, linker, embedded constants,
  bundled assets.

### Primary mitigations

1. Reproducible builds: any third party can rebuild from source and
   confirm artefact hash equality.
2. Build → sign → publish separation: signing happens on a separate,
   harder-to-compromise host (ideally air-gapped, with humans).
3. Threshold signing: N humans must sign each release.
4. Sigstore Rekor public log of all signed artefacts.
5. CI runners are ephemeral and networkless except for allowlisted
   registries.

### Residual risk

If the source repository itself is compromised (not just the runner),
reproducible builds reproduce the malicious bits. The defence is code
review + commit signing + branch protection. Out of scope for this
threat model but covered in `04-supply-chain.md`.

### Out of scope

- Source repository compromise.
- Vendor-supplied compiler compromise (Reflections-on-Trusting-Trust
  class). Mitigated by bootstrapping efforts (mrustc, GCC bootstrap).

### Detection

- Reproducibility verifier mismatch.
- Transparency log monitor flags unusual signing pattern.
- Internal: build-input audit logs.

## Composite attacks

Real attacks chain. A common composite: A2 (compromised dep) lands code
in the build, A8 (compromised build machine) doesn't help if the dep
uses the build machine's identity, and A3 (compromised update channel)
fans out to users. Each of these alone is mitigated; the chain is
mitigated by the mitigations *combining*: the lockfile blocks A2 if
the hash changes, reproducibility blocks A2 silently flipping bits at
build time, TUF root blocks A3.

Defence-in-depth math: if each layer independently blocks 99% of
attempts, three layers block 99.9999%. The assumption of independence
is the catch — the layers must fail in unrelated modes. The eight
threat models above are the unit of analysis for confirming that.

## Things explicitly *not* in any threat model

- Nation-state attackers with arbitrary zero-days in Carbon's runtime.
  We design against current state-of-the-art mitigations; we do not
  promise to survive an unbounded budget.
- Hardware backdoors at the silicon level. Out of scope; mitigated by
  hardware vendor selection, not by software.
- Coercion of the user (rubber-hose attacks). Out of scope by
  definition.
- Insider threats at Carbon (rogue maintainer with commit access).
  Mitigated by code review and commit signing, but not by runtime
  defences.

If any of the above become in-scope for your deployment, this dossier
is necessary but not sufficient.
