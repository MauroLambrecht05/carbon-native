# 08 - Code Signing, Notarisation, and Boot Integrity

## What it is

Code signing puts a cryptographic signature on a binary and the OS
checks it before execution. At-rest verification happens at install
or first run; runtime re-verification happens at every load. Together
with anti-rollback counters and secure boot integration, signing is
the layer that ties Carbon's update mechanism to a hardware root of
trust.

## Threat model

- **At-rest tamper**: an attacker who has write access to the
  installed binaries (malware running as the user) flips a bit in
  the host or a plugin and waits for the next launch.
- **Update server compromise**: see `04-supply-chain.md` and
  `12-update-mechanism.md`.
- **Rollback**: an attacker downgrades the binary to a known-vulnerable
  earlier version that is still validly signed.
- **Substitution**: the attacker replaces the binary with another
  legitimately-signed binary by the same publisher (a different
  product, an old beta).

## Why it changes the landscape

Mac App Store apps are notarised + sandboxed; Microsoft Store apps
are signed + sandboxed; Linux desktops are mostly unsigned. Electron
and Tauri sign the outer binary but do not re-verify plugins at
load. Carbon should sign and re-verify at every layer: host, plugins,
JS bytecode, assets.

## Implementation in Carbon

### Platform-native signing

Each platform has a native codesign system. Carbon must use them
because that is what the OS checks at first launch:

- **macOS**: codesign + notarisation, hardened runtime, library
  validation flag. Notarisation runs Apple's malware scanner; without
  it, Gatekeeper warns. Set `--options runtime
  --entitlements <ent>.plist`. The `com.apple.security.cs.disable-library-validation`
  entitlement is *off*; the `com.apple.security.cs.allow-jit` is *off*
  (we do not JIT). The hardened runtime closes DYLD_INSERT_LIBRARIES.
- **Windows**: SignTool with an EV code-signing certificate (for
  immediate SmartScreen reputation) or OV. Authenticode signature on
  the .exe and on every .dll, including plugin cdylibs. Cross-sign
  for older Windows versions if needed.
- **Linux**: no central signing infrastructure. Use `appimage-sign`
  for AppImage, GPG signatures alongside `.deb`/`.rpm`, and ship a
  Carbon-internal signature on the binary regardless. Verify the
  internal signature on every plugin load.

### Internal signing layer

In addition to platform signing, Carbon embeds its own signature on
every binary it loads. Why: platform signing tells you the binary
is intact at the OS level; the internal signature tells you it is
the version Carbon expected, with the manifest Carbon expected, and
gives you a uniform verification path across platforms.

Format: every cdylib carries a `.carbon_sig` section with:

- A 256-bit binary hash.
- A signature over `(version, abi, manifest_digest, anti_rollback_counter)`.
- The publisher's Sigstore identity.
- A pointer to the Rekor log entry.

The host verifies the section before calling the entry point. The
section is part of the signed binary so it cannot be added or removed
without invalidating the platform signature.

### Runtime re-verification

`dlopen` reads a binary from disk and maps it. After mapping, the
host re-hashes the in-memory pages backing the cdylib (excluding the
relocations applied by the loader, which it knows how to compute) and
compares to the manifest. This catches a class of "swap the file
between verification and load" attacks (TOCTOU at the loader level).

For the host binary itself, the equivalent is `mprotect` re-verifying
.text pages on a periodic timer. Probably theatrical for most threat
models but cheap and surfaces tampering by anti-cheat-style
overlays.

### Anti-rollback

Every signed artifact carries a monotonic counter (`anti_rollback`).
The host stores the highest seen counter per artifact identity in
TPM-backed or secure-enclave-backed storage when available, otherwise
in a sealed file in the OS keychain. On load, refuse anything with a
counter strictly less than seen.

This prevents an attacker with old-but-validly-signed binaries from
downgrading the user. It is the same mechanism iOS uses for SEP
firmware and Android uses for the bootloader.

### Secure boot integration

The host can attest its boot state to the user or to a remote service:

- **macOS**: the system already attests via DeviceCheck / App
  Attest. Use it for high-security flows (e.g. signing into a
  managed enterprise tenant).
- **Windows 11**: TPM-backed attestation via the Microsoft Platform
  Crypto Provider. Carbon can ask the TPM to quote PCR values, sign
  with an AIK, and ship that to a relying party.
- **Linux**: TPM 2.0 PCR quotes; less standardised user-mode tooling.
  Use `tss2` libraries.

This is mostly relevant for enterprise deployments and for plugins
that gate behind device-bound auth.

### Plugin verification details

The plugin manifest signature covers:

- Plugin identity (URL or OIDC subject).
- Plugin version.
- Anti-rollback counter.
- ABI version.
- Capability *requests* (so a malicious republisher cannot widen
  permissions on the user without re-prompting).
- SHA-256 of the cdylib.

If any byte of any of these changes, the signature breaks. This is
the boundary the user actually relies on.

### Notarisation rules

For macOS distribution, follow Apple's notarisation rules to the
letter. The hardened runtime + library validation rejects unsigned
plugins outright; this means every plugin that ships on macOS must
be signed by the same team that signs the host (or via an explicit
`--entitlements` allow that the user opts in to). Carbon should
embrace this rather than fight it: bundled plugins are signed by the
app publisher; runtime-loaded plugins are blocked on macOS unless
the publisher explicitly opts out of library validation, and that
opt-out is documented as a security degradation.

## Costs

- Per-platform signing infra: certificates ($$), notarisation latency
  (minutes per build), HSM for the offline root.
- Per-plugin signing: minutes per release; ongoing CI integration.
- Runtime re-verification: ~5-50 ms per plugin load; ~1 ms per host
  binary check. Run async if needed.
- Anti-rollback storage: a few KB in the keychain.

## Failure modes

- A signing certificate is leaked. Sigstore's keyless model + a
  short-lived intermediate certificate lifetime + Rekor transparency
  detection mitigate this; you can revoke and re-publish.
- The notarisation service is down; release pipeline halts.
  Mitigation: pre-stage notarisation on a release-candidate build
  before the public flip.
- Anti-rollback storage is wiped (user reset their machine; legitimate
  case). Mitigation: the counter is a *floor*, not a precise value;
  losing it lets an attacker re-show old versions, but only versions
  that have not been revoked. Pair with revocation list.
- The internal signature scheme is correct but the verification has
  a parser bug. Mitigation: fuzz the section parser like the IPC
  parser.

## Prior art

- *iOS / macOS code signing* - the canonical reference. CodeDirectory
  hashes every page; loader checks. Library validation is the
  ChromiumOS equivalent.
- *Android APK Signature Scheme v3 / v4* - block-level hashing,
  rotation-aware, with stream verification. Worth studying for
  Carbon's internal signature format.
- *Windows Defender Application Control (WDAC)* - whitelist by
  signer/hash; the enterprise gold standard. Carbon's plugin
  verification is a smaller WDAC.
- *Linux IMA / EVM* - kernel-level integrity measurement architecture.
  Available but rarely used; useful for hardened deployments.
- *Sigstore* - keyless signing. The future of code signing on Linux
  and beyond.
- *TUF + in-toto* - separate concerns of distribution and provenance.
- *Chromium Update Verification* - signed manifests with
  hash-of-binaries; rolled out 15 years ago.
- *Solana / Ethereum smart-contract verification* - tangential but
  similar shape: deterministic build + hash compare against on-chain
  registry.

## Concrete recommendations

1. Sign at three levels: platform (codesign/SignTool), Carbon-internal
   (`.carbon_sig`), and update metadata (TUF). Verify all three.
2. Anti-rollback counters per artifact, sealed to TPM/SE when
   available; refuse downgrade.
3. Hardened runtime on macOS, default-deny for plugin library
   validation; document the runtime-load policy explicitly.
4. Re-verify cdylib in-memory after `dlopen`; treat the loader as
   untrusted.
5. Publish the Rekor log entry pointer in every binary; ship a
   `carbon verify` CLI that any user can run.
