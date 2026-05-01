# 17 - Anti-Tampering and Attestation

## What it is

Anti-tampering and attestation are the answer to "is the code that
claims to be Carbon actually Carbon, on a machine that is actually in
the state I think it is in?" They are two different questions with two
different sets of techniques.

Tampering is *local*: the binary on disk, the bytecode on disk, the
plugin dylibs, the asset bundle, the in-memory text segment. Attestation
is *remote*: convincing some other party (a server, a peer) that the
local machine is in a known-good state.

Most of what ships under the "anti-tamper" label in commercial software
is theatre. The honest taxonomy distinguishes:

1. **OS-enforced integrity** (code signing, SIP, Gatekeeper, SmartScreen,
   secure boot). Real. Free. Use everything the OS gives you.
2. **Hardware-rooted attestation** (TPM 2.0 quotes, Apple Secure Enclave
   attestation, ARM TrustZone, Intel SGX EPID/DCAP). Real. Useful for
   server-trusted-client scenarios. Doesn't stop a determined local
   attacker — that's never the threat model.
3. **Application-level integrity checks** (self-hashing, encrypted text
   sections, packers, virtual-machine obfuscators). Mostly theatre once
   the attacker has a debugger. Buys 30 minutes against a script kiddie
   and zero hours against a competent reverse engineer.
4. **Anti-debug, anti-VM, anti-instrumentation**. Pure theatre against a
   patient adversary; reliably user-hostile (false positives on legitimate
   developer machines, accessibility tools, security software).

Carbon adopts (1) and (2) aggressively. It declines (3) and (4) on
principle.

## Threat model

- **Local code-replacement attacker**: replaces a Carbon binary, plugin,
  or bytecode artefact with a tampered version, then runs Carbon to do
  something the user didn't authorise. Mitigated by OS code signing, by
  Carbon re-verifying signatures at load time, and by storing high-value
  secrets in hardware-backed storage so a tampered binary cannot extract
  them without a UAC/Touch ID prompt.
- **Server attesting a client**: a remote service wants assurance that
  the connecting Carbon instance is genuine and unmodified before
  releasing licensed content, account credentials, or sensitive data.
  Mitigated by hardware-rooted remote attestation (DeviceCheck,
  WebAuthn device attestation, TPM AIK quote, Apple App Attest).
- **User-circumvention attacker**: the *user themselves* trying to bypass
  a license check or extract embedded secrets. Out of scope. If you
  ship secrets in your binary you have already lost; design accordingly.

## What changes the landscape

Operating systems have done a quiet and excellent job of building this
plumbing. macOS has Secure Enclave with Apple App Attest and DeviceCheck.
iOS has the same plus DeviceCheck assertions and Apple Attestation
Service. Windows has TPM-rooted Health Attestation, Smart App Control,
and Windows Hello. Linux has TPM 2.0 with `tpm2-tools` and IMA-EVM.
Android has Play Integrity API and StrongBox attestation.

The right move for Carbon is to *use* this plumbing, not invent over it.
Most native apps don't bother. Carbon will, and that's the differentiator.

## Implementation in Carbon

### Local integrity at startup

```text
boot:
    OS verifies code signature -> launches process
Carbon main:
    re-verifies signature on the loaded image (defense in depth)
    re-verifies bytecode artefact against signed manifest
    re-verifies each plugin dylib signature before dlopen
    populates a session-wide ProcessIntegrity struct
    refuses to load any artefact whose signature does not chain to
        a pinned root and whose manifest hash does not match
```

Re-verification is cheap (Ed25519 verifies a 32-byte hash in a few
microseconds). It catches:

- a developer who side-loaded a tampered plugin without re-signing
- a postinstall hook that mutated something after `pkg install`
- a malicious filesystem driver replacing files between OS verification
  and load (rare but real)

It does *not* catch an attacker who has root and can ptrace; that
attacker wins by definition.

### Anti-rollback for bytecode and plugins

Every signed artefact has a monotonic version counter. The host stores
the highest counter ever observed in a TPM NVRAM index (Windows/Linux),
Secure Enclave keystore (macOS), or hardware-backed Android Keystore.
Loading an artefact with a lower counter than the stored ceiling is
refused. This blocks the classic downgrade-to-known-vulnerable-version
attack on plugins and on the host itself.

Implementation note: hardware NVRAM writes are slow (10ms+ on TPM 1.2,
faster on 2.0 but still measurable) and have endurance limits. Coalesce
writes; only update the ceiling on confirmed-good install of a higher
version, not on every launch.

### Remote attestation

Three flows, in order of decreasing strength:

1. **Hardware-attested**: TPM 2.0 AIK quote on Windows/Linux; Apple App
   Attest on macOS/iOS; StrongBox attestation on Android. The TPM/SE
   signs a nonce plus a measurement of the running code with a key that
   never leaves the chip. The verifier checks the chip's manufacturer
   certificate chain and the measurement against a known-good baseline.
   This is the gold standard; it survives root.
2. **OS-attested**: DeviceCheck (Apple), Play Integrity (Google), Windows
   Health Attestation. Less granular but still rooted in OEM-signed keys
   the attacker can't forge in software.
3. **Application-attested**: self-signed nonce + binary hash. Worth
   roughly nothing against a real attacker, but useful as a sanity check.

Carbon should expose all three through a single
`carbon::attestation::quote(challenge: &[u8]) -> Quote` API and let the
deploying app choose how strong a quote to require. Default to
hardware-attested when available, OS-attested fallback, refuse to
attempt application-only.

### What we do not do

- No self-decrypting binary sections. They keep the key in the binary,
  defeating the point.
- No virtual-machine obfuscators (VMProtect, Themida-style). They are
  expensive at runtime, fragile across compiler updates, and hostile to
  legitimate debugging.
- No anti-debug tricks. A debugger attached to a Carbon process is
  almost certainly Carbon's developer or the user themselves.
- No "integrity timer" loops. They just consume CPU and trip antivirus.

## Costs

Local integrity adds ~2-5ms to startup (Ed25519 verifies are fast but
not free; signature parsing dominates). TPM quotes cost 30-200ms
depending on the chip. App Attest costs a network round trip plus the
SE operation. Budget for these as one-shots at startup or on a slow
periodic re-attestation, never per-frame.

Binary size cost is negligible (an Ed25519 verifier is < 4 KB; the
manifest parser is reused from the supply-chain pipeline).

## Failure modes

- **Compromised root key**. An attacker who gets the offline signing
  key can forge anything. Mitigation: TUF-style multi-key threshold
  signing for top-level metadata (covered in `12-update-mechanism.md`),
  HSM-backed keys, key rotation, transparency logs.
- **Compromised TPM**. Rare. The infineon ROCA bug (CVE-2017-15361) is
  the historical worst case. Mitigation: pin certificate chains; refuse
  TPMs with known-vulnerable firmware versions.
- **Replay of a valid quote**. Quotes include a server-supplied nonce.
  Make sure your verifier actually checks it.
- **Endpoint downgrade to OS-attested only**. An attacker who roots the
  device can claim no TPM is available. Mitigation: when a device's
  history shows it had a TPM, refuse the downgrade and require
  re-enrolment.

## Prior art

- **Apple App Attest** (iOS 14+, macOS 14+): documented, widely deployed.
  See WWDC 2021 "Mitigate fraud with App Attest and DeviceCheck."
- **TPM 2.0 quote** (TCG spec): used by Windows Health Attestation,
  IBM RHEL FIPS, ChromeOS verified boot.
- **Android Play Integrity / SafetyNet successor**: well-documented,
  though Google's threat model is anti-cheat rather than crypto.
- **Microsoft Pluton** (TPM-on-die for Windows 11+): the future
  baseline; Carbon should treat it as a first-class target.
