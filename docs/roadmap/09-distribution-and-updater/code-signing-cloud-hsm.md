# Code signing and cloud HSM integration

This is a feature brief, not a CHOICE. The overall shape is settled: per-OS code signing using each platform's native infrastructure, three distinct signature levels each with a different verifier, cloud HSM integration via a `signCommand` passthrough so the private key never lives on a developer's laptop, and notarization in a separate CI job that polls and staples. What's left is to write down what each piece does, what it composes with, and where the pitfalls are.

The user-facing CLI verbs that drive this work live in `01-cli/signer-and-publish.md`. The internal `.carbon_sig` runtime verification on every kernel boot is detailed in `04-security-and-capabilities/code-signing-strategy.md`. This file is about the format and pipeline glue between those two — what gets signed, how, with what tools, when in the build, and how the signatures are consumed downstream.

## The three signature levels

A carbon-native release has three signatures for three different verifiers. They look similar (all ed25519 or RSA over a hash of bytes), but they protect different things at different times against different threat models. Conflating them produces the "we signed it, why are users still getting warnings?" debugging session that has eaten months of engineer time at every desktop framework that didn't keep them straight. They are:

**1. Internal `.carbon_sig` signature.** A custom section in the `carbon-mini` binary, signed by carbon-native's own ed25519 key, verified by the kernel itself on every boot. This protects against post-install tampering: if someone modifies the binary on disk between install and run (a malware payload that patches the JS engine, an exfiltration shim that hooks the network plugin), the next launch fails the in-memory signature check and refuses to start. This is the layer the kernel knows about; it's described in `04-security-and-capabilities/code-signing-strategy.md`. The same key infrastructure also signs plugin DLLs (per `03-plugin-system/distribution-format.md`); the kernel verifies plugin signatures before `dlopen`. From this epic's perspective, `.carbon_sig` is upstream of distribution — `carbon build` produces a binary with `.carbon_sig` already attached. Distribution doesn't touch it; it just rides along inside whatever installer wraps the binary.

**2. OS code signature.** Microsoft Authenticode on Windows, Apple `codesign` (plus notarization) on macOS, GPG-detached signature on Linux. This is what the OS verifies — at install time on Windows (SmartScreen, AppLocker), at first launch on macOS (Gatekeeper), opportunistically on Linux (apt-repository signature checks, AppImage `--verify`). The OS code signature is what determines whether a user gets a scary "unverified publisher" warning when they double-click the installer. This is the layer most distribution work goes into; it's per-OS, per-tool, and the most operationally expensive of the three.

**3. Updater manifest signature.** ed25519 over the JSON manifest at `https://updates.example.com/latest-stable.json` (or wherever the channel lives). The running carbon-mini downloads the manifest, verifies the signature against a public key embedded at build time, refuses to act on the manifest if the signature is invalid, and only then downloads the artifact referenced in the manifest. This protects the update channel: an attacker who compromises the update server but not the signing key can corrupt the JSON, but the running kernel ignores corrupted manifests. The artifact itself is also separately signed (the manifest contains an ed25519 signature of the artifact bytes), so even a manifest with a "valid" attacker-controlled signature pointing at a different binary fails the artifact verification step. This is the level `updater-protocol.md` lives at.

These three are independent. Compromising any one does not get you the other two. A leaked Apple Developer ID lets an attacker ship Gatekeeper-passing macOS binaries but not modify a running carbon-mini's `.carbon_sig` verification or impersonate the updater manifest. A leaked updater key lets an attacker push manifests but not sign Windows installers (the user gets a SmartScreen warning) or sneak past `.carbon_sig`. The defense-in-depth is the point.

## Authenticode on Windows

Windows code signing is **Authenticode**, a Microsoft-defined PKCS#7 structure embedded in the PE binary. The signing cert chains to a root in the Microsoft Trusted Root Program. SmartScreen (Windows' download-warning mechanism) decides whether to warn the user based on the cert's reputation — an Extended Validation (EV) cert gets instant SmartScreen reputation; an Organisation Validated (OV) cert has to earn reputation by being installed by enough users without complaints, which can take weeks. Per `carbon-ideas/production/tauri-reference/07-signing-and-notarization.md`, since June 2023 all new code-signing certs must reside on FIPS 140-2 hardware, which means the "OV cert on a developer's disk" path is effectively closed for new issuance. Cloud HSM is the de-facto path forward.

The native signing tool is `signtool.exe` from the Windows SDK:

```
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 ^
  /f cert.pfx /p $env:CARBON_PFX_PASSWORD ^
  dist\x86_64-pc-windows-msvc\msi\myapp-1.2.0.msi
```

A few details that matter:

- **Timestamping is mandatory.** Without `/tr` (or `/t` for the older legacy timestamp), the signature becomes invalid the day the cert expires. With timestamping, signatures remain valid past cert expiry as long as the timestamp authority's response was issued during the cert's validity window. Common timestamp URLs: `http://timestamp.digicert.com`, `http://timestamp.sectigo.com`, `http://timestamp.globalsign.com/tsa/r6advanced1`. Always set one.
- **What gets signed.** The compiled `.exe` (the kernel itself), the MSI, the NSIS-built setup `.exe`, and any sidecar binaries (DLLs the app ships, if any). Authenticode signs each individually; you cannot sign one and have it cover the others.
- **SHA-256, not SHA-1.** Modern Authenticode uses SHA-256 file digest and SHA-256 timestamp digest (`/fd SHA256 /td SHA256`). SHA-1 is deprecated and SmartScreen treats SHA-1-only signatures as effectively unsigned.
- **The cert format.** A `.pfx` file (PKCS#12) bundling cert + private key, password-protected. For cloud HSMs, the cert lives in the HSM and the local-disk `.pfx` doesn't exist; signtool calls a vendor-specific API.

For cloud HSM, the conventional path is `signCommand` passthrough — carbon-native does not implement HSM protocols itself; it composes the user's existing tools. The vendor-specific tools are:

- **Azure Key Vault**: `AzureSignTool` (open-source, Microsoft-published). Configured with the Key Vault URL, client ID, client secret, and cert name. The tool authenticates against the vault, signs the artifact with the in-vault key, returns the signed binary.
- **DigiCert KeyLocker**: `smctl sign` (DigiCert's tool). Same shape; configured with KeyLocker credentials.
- **SignPath**: `SignPath.SecureBuilder` or the SignPath GitHub Action. Same shape; SignPath wraps the request in their policy/audit infrastructure.
- **SSL.com eSigner**: `CodeSignTool`. Same shape.
- **AWS KMS**: doesn't have native code-signing; would need a custom adapter (sign a digest manually, embed the signature). Less common.

In `carbon.toml`:

```toml
[signer.windows]
type = "command"
sign_command = "AzureSignTool sign -kvu $AZURE_KV_URL -kvi $AZURE_CLIENT_ID -kvs $AZURE_CLIENT_SECRET -kvc $AZURE_CERT_NAME -tr http://timestamp.digicert.com -td sha256 $FILE"
```

The `$FILE` placeholder is replaced per artifact (each MSI, each NSIS setup, the raw `.exe`). The command runs in the CI environment with whatever environment variables the runner provides. This pattern matches Tauri 2's `bundle.windows.signCommand`; we adopt the same shape so existing tutorials transfer.

What carbon-native does not do: own an HSM SDK, embed cert authentication credentials, manage cert rotation, or maintain a registry of known-good HSM providers. The user picks their HSM, writes the `signCommand`, and we shell out. This is by design — HSM landscape changes faster than we can keep up with, and a wrong choice baked into the framework is hard to undo.

## codesign + notarytool on macOS

macOS code signing is **`codesign`**, an Apple tool that embeds a PKCS#7 signature into Mach-O binaries and bundle directories. The cert is "Developer ID Application" issued via the Apple Developer Program ($99/year). `codesign` covers the install-time check; **notarization** via `xcrun notarytool` covers the first-launch check (Gatekeeper checks the notarization ticket, either stapled to the artifact or fetched on demand from Apple's CDN).

The pipeline:

```
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: Acme Corp (TEAMID)" \
  --entitlements src-carbon/entitlements.plist \
  dist/aarch64-apple-darwin/app/MyApp.app/Contents/MacOS/myapp
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: Acme Corp (TEAMID)" \
  --entitlements src-carbon/entitlements.plist \
  dist/aarch64-apple-darwin/app/MyApp.app

xcrun notarytool submit dist/aarch64-apple-darwin/dmg/MyApp-1.2.0.dmg \
  --apple-id "$APPLE_ID" --team-id "$TEAM_ID" \
  --password "$NOTARYTOOL_APP_PASSWORD" --wait

xcrun stapler staple dist/aarch64-apple-darwin/dmg/MyApp-1.2.0.dmg
```

Several things that bite people, all of which carbon-native must get right:

**Sign bottom-up, not `--deep`.** The `codesign` man page suggests `--deep` for nested bundles, but real-world experience (per `bad practises/06§5`) is that `--deep` produces fragile signatures that break on small bundle changes. Sign innermost first: helper binaries inside `Contents/Frameworks/` and `Contents/MacOS/`, then frameworks, then dylibs, then bundles, then the outer `.app`. Tauri's bundler does this correctly; `carbon-bundler` must replicate the order. Document the sequence as part of the `carbon bundle` implementation.

**Hardened Runtime is required for notarization.** `--options runtime` enables it. Hardened Runtime restricts a class of behaviours by default (no JIT, no unsigned executable memory, library validation, no environment-variable injection); each restriction can be opted out via an entitlement. Per `bad practises/06§7`, copy-pasting a permissive entitlements list (`cs.allow-jit`, `cs.allow-unsigned-executable-memory`, `cs.disable-library-validation`, `cs.disable-executable-page-protection`) effectively disables Hardened Runtime. The minimal entitlements for carbon-native are: nothing by default, `com.apple.security.cs.allow-jit` only if a plugin embeds a JIT (carbon-canvas's wgpu shader compilation might need this on some macOS versions), `com.apple.security.network.client` if the app uses the HTTP plugin. Each entitlement is a security regression; document why each one is on; review at every release.

**Notarization in a separate CI job, polling.** Per `bad practises/06§6`, notarization can take over an hour, can fail with cryptic errors (Error 65, "ticket not found", "validation failed for entitlement"), and on first submission of a new team can take a day. Putting notarization in the same CI job as the build means the job times out at 60 minutes (GitHub Actions default), the build is wasted, and re-triggering it doesn't accelerate notarization. The right pattern: build job emits unsigned `.app` and `.dmg` as artifacts; notarization job picks them up, signs, submits to notarytool with `--wait` (which polls Apple internally), receives the ticket, runs `xcrun stapler staple`, emits the stapled artifacts. The notarization job has a long timeout (several hours). On success, a publish job picks up the stapled artifacts and uploads. Cache notarization tickets keyed by binary hash — if the binary hash hasn't changed since the last notarization, reuse the ticket and skip the round-trip. This isn't a v1.0 polish; it's a v1.0 correctness requirement. CI bills add up if notarization is in the wrong place.

**Authentication: API key, not Apple ID password.** The legacy `--apple-id` + `--password` (with an app-specific password) works but is per-user and per-Apple-ID. The modern path is App Store Connect API keys: `--key /path/to/AuthKey_ABCDEF1234.p8 --key-id ABCDEF1234 --issuer 00000000-0000-0000-0000-000000000000`. Per-organization, per-purpose, revocable, doesn't rely on a human's Apple ID. CI uses API keys. We document the API-key path as the recommended one; the Apple ID path as a developer-laptop fallback.

**Cloud HSM on macOS is uncommon but possible.** The signing identity (`Developer ID Application: ...`) lives in the macOS Keychain by default; cloud HSM solutions like SignPath have macOS adapters that present the identity to `codesign` via a smartcard interface. Less common than Windows HSM use because Apple's certs are more contained (one cert per Apple Developer team, not arbitrary X.509). The `signCommand` passthrough handles this case identically to Windows.

**Sub-binaries and frameworks.** Every Mach-O object in the bundle needs a signature — every `.dylib`, every helper binary, every plugin. The carbon-mini kernel binary plus every plugin DLL the app ships gets `codesign`'d individually. Per `03-plugin-system/distribution-format.md`, plugin signing is parallel to app signing; the plugin's signed-tar bundle includes already-`codesign`'d Mach-Os for the plugin per platform.

## Linux: GPG, AppImage signatures, repository signatures

Linux has no centralised signing system. Three non-equivalent mechanisms:

**GPG-detached signature on `.deb`.** `dpkg-sig --sign builder package.deb`, or more conventionally signing the apt-repository's `Release` file. Users who install the `.deb` directly from a downloaded file don't get signature verification by default; users who install from an apt repository configured with `apt-key add` get signature verification on every `apt install` and `apt update`. Distributing `.deb`s through an apt repository (third-party or your own) is the right path for production; "download a `.deb` and double-click" is acceptable for casual distribution but doesn't hit the same security bar. We document both paths; the apt-repository path is the recommended one for serious production deployments. We do not run an apt repository ourselves; the user runs theirs. Tools like `reprepro` or `aptly` are the standard.

**AppImage embedded GPG signature.** `appimagetool --sign` (with a configured GPG key) embeds a signature inside the AppImage. `appimagetool --verify` verifies it. This is opt-in: the OS does not verify on launch; the user runs the verify command if they care. Worth doing because some users do verify, but it's not load-bearing the way Authenticode is on Windows.

**The carbon-native ed25519 updater signature.** Independent of any of the above. The updater archive (the `.AppImage.tar.gz` or just the AppImage file, depending on update strategy) is signed by the carbon-native ed25519 updater key, and the running carbon-mini verifies that signature before applying any update. This is the layer that protects the update channel; the GPG / repository signatures protect the install channel. Two separate signatures, two separate keys, two separate threat models.

The Linux signing pipeline is, accordingly, less centralised than Windows or macOS — not because the engineering is harder but because there's no single OS-mandated checkpoint. We sign `.deb`s with GPG (opt-in), produce signed apt-repository metadata when the user configures it, and always sign the updater archive with the carbon-native ed25519 key.

## The signCommand passthrough pattern

The single most important architectural call in this document: **carbon-native does not implement HSM protocols, does not embed signing tools, does not maintain a list of supported HSM providers.** Instead, the user configures `signCommand` in `carbon.toml`, the build pipeline shells out to that command per artifact, and the result is a signed file. This is what Tauri 2 does (`carbon-ideas/production/tauri-reference/07-signing-and-notarization.md§Custom sign command`); we copy the model.

Why: HSM landscape changes. The Microsoft signing-cert ecosystem alone has shipped at least four meaningful changes in the last five years (FIPS 140-2 mandate, Authenticode dual-signing for SHA-1 deprecation, the pivot from on-disk certs to HSM, AzureSignTool maturity). Hard-coding any specific HSM API would mean re-cutting the framework every time a vendor changes their interface. The `signCommand` passthrough is forward-compatible by design — when SignPath ships a new tool, the user updates their `carbon.toml`, no framework change required.

The cost: the framework cannot validate that the command will work. If the user mistypes a flag, the build fails. If the HSM is down, the build fails. We surface those as structured errors (`Cnnnn` codes per `01-cli/error-ux.md`) but we don't prevent them. This is the right tradeoff for v1; a more opinionated "managed HSM" feature could be built later if customer demand warrants.

What carbon-native does provide:

- **A `signCommand` template language.** `$FILE` for the artifact path; `$DIGEST_ALGO` for the configured digest; `$TIMESTAMP_URL` for the configured timestamp authority. Future placeholders as needed.
- **Per-target `signCommand` config.** `[signer.windows]`, `[signer.macos]`, `[signer.linux]`. The build pipeline picks the right one per artifact target.
- **Verification step per signed artifact.** After signing, run a verify command (e.g., `signtool verify /pa $FILE` on Windows, `codesign --verify --strict $FILE` on macOS, `gpg --verify $FILE.sig $FILE` on Linux) to confirm the signature is well-formed before publishing. Catches a class of "the sign command silently failed" bugs.
- **Cache by file hash.** If the artifact bytes haven't changed since the last sign, re-use the prior signature. Saves HSM round-trips and notarization round-trips on no-op rebuilds.

## When in the build does signing happen?

The flow:

```
carbon build           → produces unsigned binary + bundle in ./dist/
carbon bundle          → wraps into installer formats (NSIS, .app, .deb, AppImage)
carbon signer sign     → signs each installer (or the binary directly, depending on OS)
[notarization job]     → submits .app and .dmg to notarytool, polls, staples
carbon publish app     → uploads + manifest + channel update
```

Each step's inputs and outputs:

1. **`carbon build`** produces `carbon-mini.exe` (or per-OS equivalent) plus the bytecode bundle plus plugin DLLs. The kernel binary already has its `.carbon_sig` from the framework's internal signing key (or a development unsigned variant). Output: raw artifacts in `./dist/`.
2. **`carbon bundle`** wraps the artifacts into per-OS installer formats. Output: `MyApp-1.2.0-x64-setup.exe` (NSIS), `MyApp-1.2.0.msi` (MSI), `MyApp-1.2.0.dmg` (DMG containing the `.app`), `myapp_1.2.0_amd64.deb`, `MyApp-1.2.0.AppImage`.
3. **`carbon signer sign`** invokes the configured `signCommand` per artifact. Output: each installer is now Authenticode-signed (Windows) or codesign-signed (macOS) or GPG-signed (Linux opt-in). The macOS notarization staple isn't yet attached; that's the next step.
4. **Notarization (separate CI job)** picks up the macOS `.app` and `.dmg`, submits to notarytool, polls until done, runs `stapler staple`. Output: stapled `.app` and `.dmg`.
5. **`carbon publish app`** verifies all signatures (calls verify commands per step 3), generates the updater manifest, ed25519-signs the manifest, uploads everything to the configured destination, atomically updates the channel manifest. Output: published artifacts at the channel URL.

The boundary between `bundle` and `sign` is intentional: signing is a separate verb because it's the step that talks to external infrastructure (HSMs, notary services). Building can run on any developer's laptop; signing is a CI-or-trusted-host concern. The CLI surface enforces that: `carbon build && carbon bundle` produces an unsigned dev artifact; `carbon publish` refuses unsigned artifacts (with a clear error pointing at `carbon signer sign`).

## Cross-references

- **`01-cli/signer-and-publish.md`**: the `carbon signer generate/sign/verify/rotate` and `carbon publish app/plugin/status/rollback/yank` verbs. The user-facing CLI surface that drives this work.
- **`04-security-and-capabilities/code-signing-strategy.md`**: the internal `.carbon_sig` runtime verification on every kernel boot, plus plugin signing using the same ed25519 key infrastructure. Different threat model from this file; same key mechanics.
- **`03-plugin-system/distribution-format.md`**: plugin signed-tar bundle. Signing infrastructure is shared with apps; per-publisher pubkey lives in either the marketplace index or `carbon.toml [publishers]`.
- **`installer-formats.md`**: which installer formats need signing (all of them, in different ways).
- **`updater-protocol.md`**: the third signature level — the manifest signature. Same ed25519 keypair mechanics; different verifier (the running kernel).
- **`channels-and-rollouts.md`**: updater key rotation via cross-signed keyring; same key infrastructure as updater manifest signing.

## What carbon-native does and does not commit to

**Commits to:** `signCommand` passthrough as the universal HSM integration mechanism; bottom-up `codesign` order on macOS; notarization in a separate CI job with poll-and-staple; minimal Hardened Runtime entitlements (default to nothing, add only what plugins genuinely need); SHA-256 + RFC 3161 timestamping on Windows; ed25519 updater key separate from OS code-signing keys; signature verification step after every sign step; cache-by-hash to avoid redundant HSM round-trips.

**Explicitly does not commit to:** owning an HSM SDK; managing cert rotation; running a centralised "carbon signing service"; supporting the Microsoft Store / Mac App Store at v1.0 (those have signing-shape implications that interact with the App Sandbox, separate work); auto-discovering HSM credentials (the user configures `signCommand` explicitly); auto-installing signing tools (per `bad practises/06§2`, `doctor` reports missing tools and prints install URLs but never auto-downloads — the same rule as the rest of the CLI per `01-cli/doctor-and-diagnostics.md`).

## Open sub-questions

1. **Universal `signCommand` or per-format?** Today the doc proposes per-OS signing config. Per-format (one for MSI, one for NSIS-setup-exe, one for `.app`, one for `.dmg`) might be necessary if the same OS uses different signing for different formats — the MSI sign and the NSIS-setup-exe sign are both signtool, but the macOS `.app` sign and `.dmg` sign are conceptually different (one is `codesign` of the bundle, the other is `codesign` of the disk image). Lean: per-format config slots, with sensible defaults that group by OS.
2. **What happens if `signCommand` is missing in production?** `carbon publish app` refuses to upload unsigned artifacts. But `carbon bundle` without `signCommand` produces unsigned artifacts and a clear warning. Documenting the boundary: `bundle` is allowed to produce unsigned outputs (development); `publish` requires signatures (production).
3. **How does the CI job pass HSM credentials to `signCommand`?** Environment variables, populated from the CI's secret store. We document the conventional names (`AZURE_KV_URL`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_CERT_NAME` for Azure Key Vault; equivalent for other vendors) but don't enforce them — `signCommand` is opaque from carbon-native's perspective.
4. **Notarization caching: where does the cache live?** Probably alongside the build cache (`05-build-pipeline/`), keyed by binary SHA-256. Persists across CI runs. ~MB-scale on disk per cached ticket.
5. **What's the format-version compatibility for the macOS notarization ticket?** Apple has changed notarization tooling several times (`altool` deprecated in favour of `notarytool`, App Store Connect API key path added). Lean: target current `notarytool` only; `altool` is dead.
6. **Does signing happen per-architecture or after lipo?** For macOS universal binaries, the conventional path is sign after `lipo`-merging (so the universal binary has a single signature covering both architectures). For per-arch builds, sign each separately. Document the order; `carbon bundle` handles the choice based on the universal/per-arch config.
7. **GPG signing on Linux: opt-in or default?** Today the doc says opt-in. The argument for default-on: it's free, and apt repositories sometimes require it. The argument for opt-in: many Linux developers don't have a GPG key and onboarding one is friction. Lean: opt-in via `[signer.linux]`; document that production deployments should turn it on.
