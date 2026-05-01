# Code signing strategy

Code signing in carbon-native happens at three distinct levels, with three different signing keys, three different verifiers, and three different threat models. Conflating them is the single most common mistake in framework signing stories — Tauri's and Electron's docs both gloss over the distinction in places — and getting the layers right is what separates a credible signing story from one that's mostly theatre.

The three levels are: **(1)** the Carbon-internal `.carbon_sig` Ed25519 section embedded in plugin DLL bodies, verified by the carbon-native runtime *before* it calls `dlopen`; **(2)** the OS-native code signature (Authenticode on Windows, codesign+notarytool on macOS, GPG-detached on Linux), verified by the OS at install time and at first launch; **(3)** the updater manifest signature, an Ed25519 signature over `latest.json`, verified by `carbon-mini` before downloading any update bytes. Each layer defends against a different threat. Each layer has its own key, its own rotation policy, its own verifier. The layers compose: an attacker who breaks any one of them still has to break the others to land malicious code in a running carbon-native app.

This file describes all three layers, how they fit together, what's signed by whom, and what the operational discipline looks like. It cross-references `01-cli/signer-and-publish.md` (the `carbon signer` CLI surface), `03-plugin-system/signing-and-trust.md` (plugin-side trust establishment), and `09-distribution-and-updater/code-signing-cloud-hsm.md` (the cloud-HSM signing infrastructure that hosts production keys).

## Layer 1: the Carbon-internal `.carbon_sig` section

Every plugin DLL — `.dll` on Windows, `.dylib` on macOS, `.so` on Linux — ships with an embedded `.carbon_sig` section in the binary's body. The section carries an Ed25519 signature over a digest computed from `(plugin_id, version, abi_version, manifest_digest, anti_rollback_counter, sha256_of_loadable_segments)`. The signing key is the plugin author's Ed25519 private key, registered in the app's `carbon.toml [publishers]` table or in the user's `~/.carbon/trusted_publishers.toml`.

The verification happens in the runtime, *before* `dlopen` is called. The flow is: open the file with read-only access, parse the binary's section table to find `.carbon_sig`, extract the Ed25519 signature, recompute the digest from the file contents, look up the publisher's public key from the trust store, verify. Only on a successful verification does the runtime proceed to `dlopen`. A missing section, a malformed signature, an unknown publisher, or a digest mismatch produces a structured error referencing the plugin and the failure mode, and the load is aborted.

The reason this layer exists is structural: the OS's code signature (Layer 2) is a real defense, but it's not a defense the carbon-native runtime can re-verify on every plugin load without going through OS APIs that vary per platform and that don't always re-verify in-memory pages after loading. Layer 1 gives us a uniform, cross-platform, re-checkable signature that the runtime owns end-to-end. It's also the layer where anti-rollback lives — the `anti_rollback_counter` baked into the signed digest is compared against the highest counter previously seen for this plugin id, persisted in the OS keychain. A downgrade attack (an attacker substitutes an older-but-validly-signed plugin version with a known vulnerability) is rejected at Layer 1, even if Layer 2 says the bytes are fine.

The format of `.carbon_sig` is: a fixed 4-byte magic (`C\0SIG`), a 1-byte format version, a 32-byte SHA-256 digest of the manifest, a 32-byte SHA-256 digest of the loadable segments (computed by walking the section table and hashing only the segments that get mapped into memory at load time, in canonical order), an 8-byte little-endian `anti_rollback_counter`, a 32-byte Ed25519 public key (the publisher's), and a 64-byte Ed25519 signature over everything above. Total: 173 bytes. The section is aligned to a 16-byte boundary; trailing padding is zeroed.

The `loadable_segments` digest is the load-bearing part. We deliberately hash only the bytes the OS loader will map (.text, .rodata, the relocated parts of .data) and not the section headers, debug info, or symbol tables. The reason: section headers and debug info can vary between identical builds across platforms (different timestamps, different toolchain metadata) and re-hashing them would produce gratuitous signature failures on otherwise-equivalent binaries. The relocations applied by the loader are computable in advance from the section table, so the runtime can compute the post-relocation digest of mapped pages and compare against the signed digest without re-verifying every byte of the file. This is the same trick `iOS CodeDirectory` uses (page-by-page hashes of the loaded segments, computed once and re-checkable cheaply) and it's what makes runtime re-verification feasible at every plugin load without paying tens of milliseconds per load.

The signing happens via `carbon signer sign-plugin <path/to/plugin.dll> --key <publisher.key>`, detailed in `01-cli/signer-and-publish.md`. The CLI computes the digest, asks for the signature (either from a local key file or from a cloud HSM via `signCommand`, see Layer 3 discussion below), and patches the `.carbon_sig` section into the binary. The unsigned binary is rejected by the runtime with a clear error; there is no `--allow-unsigned` flag in production, and the dev-mode flag that does exist is loud about its use.

The trust establishment is documented in `03-plugin-system/signing-and-trust.md`. The short version: an app's `carbon.toml` lists trusted publisher keys (`[publishers.foo] key = "ed25519:..."`); an app loading a plugin signed by an unlisted publisher fails. Users installing third-party plugins go through a `carbon plugin trust <publisher>` flow that adds the publisher's key to their global trust store, with the friction calibrated to be slightly uncomfortable (a confirmation prompt, not a one-click). The TOFU pattern (record the key on first install, trust it forever) is *not* the default — the threat-model file lists "user installs plugin while connected to attacker's wifi" as the case TOFU loses to.

## Layer 2: the OS code signature

Layer 2 is what the operating system checks. Its threat model is "an attacker has tampered with the installed binary on disk after the user installed it" plus "an attacker is shipping a backdoored version of the binary with a forged claim of being from the developer." Layer 2's verifier is the OS itself; we participate by signing correctly per platform and by not requesting entitlements we don't need.

### Windows: Authenticode

Authenticode signatures cover the kernel binary (`carbon-mini.exe`), every plugin DLL, the installer (`.msi` or `.exe`), and any other distributed executables (`carbon.exe` if we ship it). The signature is verified by the Windows loader at process load time, by SmartScreen at download/install time, and by the user's antivirus at scan time. The certificate is an EV (Extended Validation) Code Signing Certificate from a CA in the Microsoft Trusted Root Program; EV is required for immediate SmartScreen reputation (an OV cert builds reputation slowly and produces "unrecognised app" warnings until enough installs have happened).

Cross-signing for older Windows versions is not a v1 concern; we target Windows 10 1903+ which understands modern Authenticode without the legacy cross-sign dance. Timestamping is via DigiCert's RFC 3161 timestamp service (`http://timestamp.digicert.com`), which means the signature remains valid past the cert's expiry as long as it was timestamped while the cert was current.

The signing tool depends on the build environment. On a Windows build agent: `signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /f cert.pfx /p $env:CARBON_PFX_PASSWORD <file>`. On a Linux/macOS build agent: `osslsigncode sign -h sha256 -t http://timestamp.digicert.com -pkcs12 cert.pfx -pass <pass> -in <file> -out <file>.signed`. The cross-platform path matters because we want CI to be able to produce signed Windows builds without a Windows runner (cost, complexity); `osslsigncode` is the way.

### macOS: codesign + notarytool

The macOS signing dance is the most painful and the most fragile. Three things have to happen, in order:

First, **codesign each binary individually, bottom-up.** Plugin DLLs first; then `carbon-mini.app/Contents/MacOS/carbon-mini`; then the `.app` bundle wrapper. The signature on the app bundle covers the bundle's `Info.plist` and a CodeDirectory hash of every embedded binary, which is why bottom-up matters — re-signing a binary inside an already-signed bundle invalidates the bundle signature.

We deliberately **do not use `--deep`**. The `--deep` flag tells codesign to recursively sign every binary it encounters under the bundle, with the same identity and entitlements. It is the easy thing; it is also the wrong thing, because it papers over signing mistakes (an unsigned plugin gets silently signed) and it applies the bundle's entitlements to plugins that may not need them. Apple's documentation has carried "do not use `--deep` for production signing" as a recommendation for years, and Tauri's signing docs miss this; we pick it up explicitly.

The right pattern is `find Contents/Frameworks -name "*.dylib" -exec codesign ... {} \;` (sign each plugin individually, with the entitlements it actually needs), then `codesign Contents/MacOS/carbon-mini` (sign the kernel), then `codesign carbon-mini.app` (sign the bundle). Each step uses an explicit entitlements plist tailored to that binary; the kernel's plist is different from a plugin's plist.

Second, **notarize via notarytool.** The signed `.app` (or `.dmg`, or `.pkg`) is uploaded to Apple's notarization service: `xcrun notarytool submit MyApp.dmg --apple-id $APPLE_ID --team-id $TEAM_ID --password $NOTARYTOOL_APP_PASSWORD --wait`. Apple's malware-scanning service runs static analysis, checks the signature, validates the hardened runtime, and returns a notarization ticket if everything passes. The "wait" flag blocks until notarization completes, typically 5–15 minutes. Without notarization, Gatekeeper warns the user on first launch ("MyApp can't be opened because Apple cannot check it for malicious software"), which is a customer-facing UX failure.

Third, **staple the notarization ticket** with `xcrun stapler staple MyApp.dmg`. Stapling embeds the notarization ticket in the artifact, so first-launch verification works offline (without it, the OS has to fetch the ticket from Apple, which fails on a fresh install with no internet).

The **Hardened Runtime entitlements** are minimal and explicit. We refuse the default `com.apple.security.cs.allow-jit` (we are not a JIT runtime; QuickJS is an interpreter), the default `com.apple.security.cs.allow-unsigned-executable-memory` (we don't allocate executable memory at runtime), and the default `com.apple.security.cs.disable-library-validation` (library validation is exactly what we want; it makes `dlopen` of unsigned dylibs fail at the OS level, complementing our Layer 1 check). We *do* request, for some plugins: `com.apple.security.network.client` (for `carbon-net`), `com.apple.security.device.audio-input` (for any audio-input plugin), `com.apple.security.files.user-selected.read-write` (for plugins that show file-open dialogs). Each request is documented in the entitlements plist with a comment explaining why it's needed.

The reason refusing `cs.allow-jit` matters is: it's the entitlement framework templates routinely set, and once set, the binary inherits a set of weaker memory protections (W^X relaxation, dyld_insert_libraries permissiveness) that we don't need and that increase the attack surface. The minimal-entitlement posture is what Apple's [Hardened Runtime documentation recommends](https://developer.apple.com/documentation/security/hardened_runtime); we follow it exactly.

For **runtime-loaded plugins** specifically: macOS's library validation flag refuses to `dlopen` a dylib not signed by the same Team ID as the parent binary, *unless* `com.apple.security.cs.disable-library-validation` is set. We deliberately keep library validation enabled, which means **every plugin macOS users load has to be signed by the same Team ID as the carbon-mini host they're loading into**. For first-party plugins shipped with the app, this is fine (the developer's Team ID signs all of them). For third-party plugins, this is a problem — the user has to trust the app's Team ID, but the plugin author has a different Team ID. Our resolution: third-party plugins on macOS go through a `carbon plugin install` flow that re-signs the plugin against the app's local signing identity (a per-user dev cert that carbon manages), with the user's explicit consent. This is awkward but correct; the alternative is disabling library validation, which the source material in `features/security/08` notes is "documented as a security degradation."

### Linux: GPG-detached

Linux has no central signing infrastructure analogous to Authenticode or codesign. We ship detached GPG signatures alongside artifacts (`.deb`, `.rpm`, AppImage), for distributions and users who want to verify them, and we sign with a dedicated GPG key whose fingerprint is published on our docs site and ideally in the major keyserver pools. The convention is `gpg --detach-sign --armor MyApp.deb` producing `MyApp.deb.asc` next to it.

For AppImage specifically, `appimage-sign` embeds a signature into the AppImage itself, which `appimagetool --check` can verify. The signature format is gpg-shaped; the same key works.

The Layer 1 `.carbon_sig` is the carbon-native-internal verification on Linux; Layer 2's GPG signature is the convention for users and packagers who want an independent integrity check at the OS level. Some distros (Debian, Fedora) sign their package metadata themselves and re-sign on ingestion; that's their layer, not ours.

### A note on the OS-level signature's role

Layer 2's job is the install-time and first-launch threat model. Once the binary is loaded, Layer 2 doesn't help against an attacker who has user-level write access to swap the file out. That's Layer 1's job, plus the runtime re-verification it does on every plugin load. Layer 2 is the OS's contract with the user; Layer 1 is the framework's contract with itself.

## Layer 3: the updater manifest signature

The updater manifest is `latest.json`, served from the configured update endpoint, polled by `carbon-mini` to check for updates. The manifest carries a list of platform builds (`windows-x86_64`, `darwin-aarch64`, etc.), each with a URL and an Ed25519 signature *of the binary archive* (not of the manifest itself). The manifest's overall integrity is protected by an Ed25519 signature over the manifest body, with the public half pinned in `carbon-mini`'s binary.

The verification flow inside `carbon-mini`: fetch `latest.json` over the cert-pinned TLS connection, verify the manifest signature with the pinned public key (this is the "we trust the manifest") step, parse the manifest, identify the platform-specific entry, fetch the binary archive, verify its Ed25519 signature against the value in the manifest (this is the "the bytes are what the signed manifest said they should be" step), then verify the OS code signature (Layer 2), then verify the Carbon-internal signature on each plugin in the archive (Layer 1). Three verifications, three keys, three opportunities to refuse a malicious update.

The manifest signature key is separate from the per-plugin Layer 1 keys and from the per-platform Layer 2 certs. It is the **release-channel signing key**, owned by the carbon-native team, rotated on a 12–24 month cadence. The format is minisign-compatible (per `runtime-v1/03-publish-and-updater.md`), which means third parties with `minisign(1)` can independently verify any release artifact.

The cloud HSM integration is the operational story for keeping the release-channel key safe. The key never lives on a developer's laptop; it lives in a cloud HSM (Azure Key Vault, AWS CloudHSM, DigiCert KeyLocker, or SignPath, depending on what the deploying organisation chooses), and the signing operation is invoked through `signCommand` configuration:

```toml
# carbon.config.toml
[signing.windows]
command = "azuresigntool sign -kvu $AZURE_KV_URL -kvi $AZURE_KV_CLIENT_ID -kvs $AZURE_KV_SECRET -kvc $AZURE_KV_CERT {{file}}"

[signing.macos]
command = "rcodesign sign --remote-signer azure-key-vault --kv-url $AZURE_KV_URL --kv-cert $AZURE_KV_CERT {{file}}"

[signing.update_manifest]
command = "azure-keyvault-ed25519-sign --vault $AZURE_KV_URL --key carbon-update-key --in {{file}} --out {{file}}.sig"
```

`signCommand` is invoked by `carbon publish app` and `carbon signer sign-update`, with `{{file}}` substituted at invocation time. The CLI never holds the private key in memory; it holds a configuration that delegates to the HSM. A compromised CI runner can sign arbitrary files (within the HSM's authentication scope), but cannot exfiltrate the key itself, and the HSM logs every signing operation for forensic audit. This is the standard cloud-HSM-for-code-signing pattern; full provider-specific mechanics are in `09-distribution-and-updater/code-signing-cloud-hsm.md`.

The anti-rollback counter is in the manifest as a monotonic `release_counter` field. `carbon-mini` persists the highest counter seen, in the OS keychain (per `secret-handling.md`'s keychain integration). A manifest with a counter strictly less than the persisted maximum is rejected. This blocks the "attacker substitutes an older-but-validly-signed manifest pointing to a known-vulnerable version" attack.

The full TUF five-role-key model — separate root, targets, snapshot, timestamp keys, with offline root and threshold signing — is *not* what v1 ships. v1 ships a single Ed25519 release-channel key, plus the cert pinning, plus the anti-rollback counter, plus the platform code signatures, plus Layer 1. That's already four layers an attacker has to defeat to ship malicious code; the fifth and sixth (TUF role separation, threshold humans) are v2 work. The reason for the staged approach is operational: TUF is genuinely complex, and shipping it badly is worse than shipping a simpler thing well. Notary's TUF-based registry took years to stabilise; we're not doing that in v1.

## What signs what, summarised

| Artifact | Layer 1 (`.carbon_sig`) | Layer 2 (OS) | Layer 3 (manifest) |
|---|---|---|---|
| `carbon-mini.exe` (kernel) | n/a | yes | n/a (the kernel is the verifier) |
| First-party plugin `.dll` | yes | yes | n/a |
| Third-party plugin `.dll` | yes | yes (re-signed on macOS) | n/a |
| `latest.json` (update manifest) | n/a | n/a | yes |
| Update binary archive (`.tar.gz`/`.zip`) | n/a | the contents are signed | the archive hash is signed in the manifest |

The kernel itself doesn't carry a Layer 1 signature because it's the thing doing the verifying; checking your own signature with your own pinned key is circular (an attacker who replaced the kernel replaced the verifier). The kernel relies on the OS code signature (Layer 2) for its own integrity, plus the boot-time integrity provided by the OS, plus any platform-specific runtime checks (page-level CodeDirectory hashing on macOS).

## Cross-references and division of labour

This file describes the *strategy* — what gets signed, with what key, by what authority, against what threats. The mechanical details live elsewhere:

- `01-cli/signer-and-publish.md` — the `carbon signer` CLI surface. How a developer generates keys, signs plugins, signs releases. The user-facing commands.
- `03-plugin-system/signing-and-trust.md` — the plugin-side trust establishment. How the runtime decides which keys to trust, where the trust store lives, the `carbon plugin trust` flow.
- `09-distribution-and-updater/code-signing-cloud-hsm.md` — the cloud-HSM operational story. Provider-specific configuration (Azure Key Vault vs DigiCert KeyLocker vs SignPath), the `signCommand` plumbing, the audit-log integration.
- `09-distribution-and-updater/auto-update.md` — the updater's runtime behaviour. How the manifest is fetched, when verification happens, what UI the user sees.

The threat model these layers defend against is in `threat-model.md`; specifically the "tampering with installed binaries" and "compromise of the update channel" entries.

## Operational discipline

A few practices that make the signing story work in operation rather than theatrically.

**The release-channel key never touches a developer machine.** It lives in the cloud HSM. CI invokes `signCommand`. The `carbon-native` team has a documented incident-response procedure for "the HSM is compromised" (rotate, publish a kill-pin update through the existing-key channel, audit logs).

**Plugin authors using cloud HSMs for their own keys are encouraged.** First-party plugins all use HSM signing. Third-party plugin authors who can afford it (DigiCert KeyLocker is the cheapest credible option, around $500/year) are documented as the recommended path; for hobbyist plugins, a local key encrypted with `argon2id`-derived password is acceptable, with the password stored in the OS keychain.

**Key rotation is rehearsed.** Every minor release that doesn't rotate the release-channel key still walks through the rotation procedure on a staging environment, so when a real rotation is needed, it's not a panic. Same for the per-platform code-signing certs (which expire on 1–3 year cycles and need periodic renewal).

**Signature failures are loud.** A plugin that fails Layer 1 verification produces a `miette`-style structured error referencing the plugin path, the publisher key the manifest expected, the digest the runtime computed, and a remediation pointer ("`carbon plugin verify <path>` to investigate"). Same for Layer 2 failures (the OS does the loud-failing) and Layer 3 (the updater logs the failure and refuses the update).

**The signing story is documented end-to-end in `SECURITY.md`.** A user who wants to verify the integrity of a carbon-native installation can follow documented steps: run `carbon verify` (which checks Layer 1 on every loaded plugin), check the OS-reported code signature (Layer 2), and verify the latest release against the update endpoint independently with `minisign -V`. Each layer is documented with the specific command.

## Failure modes

**Cert expiry breaks fresh installs.** The Authenticode and codesign certs expire on 1–3 year cycles; if we let one expire without renewal, fresh installs of the affected version fail. Mitigation: certs are tracked in the security WG's calendar, renewals scheduled 60 days before expiry, the renewal process is rehearsed.

**Notarization service downtime blocks releases.** Apple's notarytool occasionally has multi-hour outages. Mitigation: pre-stage notarization on release candidates 24+ hours before the public flip; if production notarization fails, hold the release and retry rather than ship unnotarized.

**Cross-platform osslsigncode drift.** osslsigncode's output occasionally differs from signtool's in ways Windows accepts but third-party verifiers don't. Mitigation: validate signatures with both signtool (when run on Windows) and osslsigncode after every major osslsigncode upgrade; treat divergence as a release blocker.

**Library-validation failure on macOS for third-party plugins.** The "every plugin must be signed by the app's Team ID" constraint is hostile to third-party plugin authors. Mitigation: the `carbon plugin install` flow that re-signs is the documented path; users who refuse to re-sign are documented as opting into the (degraded) `disable-library-validation` mode with explicit consent.

**Anti-rollback counter wiped by user reset.** A user who fully resets their machine loses the persisted highest-counter; an attacker can subsequently re-show old versions. Mitigation: the counter is a floor, not a precise value; we pair anti-rollback with a published revocation list (yanked versions are rejected at the manifest layer regardless of counter).

**Cloud-HSM authentication credential leaked.** A CI runner's HSM client secret is exposed; an attacker can sign arbitrary artifacts. Mitigation: HSM credentials are short-lived (24-hour OIDC tokens via GitHub Actions OIDC + Azure federated credentials; no long-lived secrets); audit logs detect anomalous signing activity; the kill-pin channel can rotate keys faster than an attacker can deploy a malicious release.

**A CA in our pinned set issues a cert for our update domain to an attacker.** The cert pinning (network-security-stance.md) defends against this; an attacker with a forged cert from a trusted CA can't pass the pin check.

## Effort

Layer 1 (the `.carbon_sig` section, runtime verifier, anti-rollback): ~3 weeks. The format is small; the verifier is conventional Ed25519; the binary-section patching uses `goblin` for parsing and `object` for writing. The anti-rollback storage uses `keyring-rs`.

Layer 2 (the per-platform code signing in CI): ~2 weeks. The Windows path with osslsigncode, the macOS path with codesign+notarytool+stapler, the Linux GPG path. Plus 1 week for the cloud-HSM `signCommand` integration.

Layer 3 (the updater manifest signing and verifier): ~2 weeks. The Ed25519 signing, the manifest format, the verifier in `carbon-mini`, the anti-rollback counter integration.

Documentation (`SECURITY.md`, the cross-referenced files): ~1 week.

Total: ~9 weeks for the full three-layer story. The layers can ship independently — Layer 2 first (it's what the OS demands), then Layer 1 (the runtime improvement), then Layer 3 (when the updater channel exists).

## What v1.0 success looks like

A user downloads a carbon-native app installer. The installer is Authenticode-signed (Windows) / notarized and stapled (macOS) / GPG-signed (Linux); the OS reports the developer's identity at install time without warning. The user runs the app; the kernel verifies every plugin's `.carbon_sig` before loading it; an unsigned or tampered plugin produces a clear error and the load fails. The app polls the update endpoint over a cert-pinned TLS connection; the manifest is signature-verified against the pinned key; the binary archive is verified against the manifest's signature; the new binary's OS code signature and Carbon-internal signature are both verified before the swap-and-restart. The anti-rollback counter is persisted in the OS keychain and rejects any downgrade.

A security researcher who wants to independently verify the chain can: download `carbon-mini-vX.Y.Z.zip`, verify the OS-native signature with `signtool verify` / `codesign --verify` / `gpg --verify`, verify the Carbon-internal signature with `carbon verify`, fetch the manifest, verify it with `minisign`, cross-check the SBOM. Every layer is independently checkable by a third party.

We don't claim "no compromise can ever happen." We claim a defensible v1 signing posture: three layers, three keys, three threat models, all composed.

## Open sub-questions

1. **Sigstore keyless signing as v1.x or v2?** Sigstore's model — sign without long-lived keys via OIDC, publish to the public Rekor transparency log — is structurally better than long-lived Ed25519 keys for the supply-chain story. The verifier-side tooling on Windows desktop is still maturing; we ship traditional Ed25519 for v1 and consider Sigstore once `cosign verify` is reliable cross-platform. The Project Everest-style "verified crypto end to end" path is interesting but orthogonal; HACL\* / aws-lc-rs is good enough.

2. **What's the policy for the third-party-plugin re-signing on macOS?** The `carbon plugin install` flow re-signs plugins against a per-user dev identity; this is the path that keeps library validation enabled. But it requires the user to have a dev identity, which most users don't. Plausibly we provision a per-user identity automatically the first time `carbon plugin install` runs; needs UX work.

3. **TUF migration timing.** v1 ships a single release-channel key. v1.5 or v2 should consider the full TUF five-role model, especially if a public plugin marketplace is in scope. The transition path needs to be documented before the v1 key infrastructure ossifies.

4. **Should the kernel itself carry a `.carbon_sig` (despite being the verifier)?** A `carbon verify --self` command that re-hashes the running kernel's pages and compares against an embedded digest is theatre against most threats but does flag anti-cheat-style overlay tampering. Probably v1.x; not a v1 priority.

5. **What's the EOL policy for old release-channel keys?** Once we rotate from key v1 to key v2, do clients still trust v1-signed manifests? For how long? Probably a 90-day grace window where both keys are accepted, then v1 is removed. Documented in the rotation procedure.
