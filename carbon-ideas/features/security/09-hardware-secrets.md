# 09 - Hardware-Backed Secrets

## What it is

Hardware-backed secrets store keys outside the CPU's main address
space - in a TPM, a Secure Enclave, an HSM, a TEE - so that
arbitrary read of process memory does not exfiltrate them. The key
operations (sign, decrypt, derive) happen inside the secure module
and the result is returned. The host can use a key it cannot read.

## Threat model

- **Memory disclosure**: an attacker has read access to host memory
  (heartbleed-style, JIT spectre, malicious plugin in tier 0/1).
  Goal: dump the key.
- **Cold-boot attack**: laptop stolen with screen unlocked or
  recently powered off; attacker freezes RAM and reads keys.
- **Process compromise**: attacker has full control of the host
  process. The hardware module remains a black box.
- **Cross-app exfiltration**: another app on the same machine tries
  to read the user's keys. OS-bound key storage prevents this.

## Why it changes the landscape

Most desktop apps store keys in the user's home directory (encrypted
by a key derived from a password, or worse, plaintext). Hardware-
backed storage is widely available - every modern laptop has a TPM
or T2/SE - and almost no app uses it because the APIs are platform-
specific. Carbon should hide the platform behind a uniform Rust API
and use hardware backing by default.

## What each platform offers

### macOS / iOS - Secure Enclave and Keychain

The Secure Enclave is a separate ARM coprocessor (T2 chip on Intel
Macs, integrated on Apple Silicon). It holds keys; the OS asks the
SEP to perform operations.

- **Keychain Services**: high-level API; per-app, per-user, OS-bound.
  Use `kSecAttrTokenIDSecureEnclaveSecureElement` to bind a key to
  the SEP. Supports ECDSA P-256 and ECIES.
- **CryptoTokenKit / DeviceCheck / App Attest**: app-instance
  identity, device-bound key for attestation.
- **Local Authentication**: gate key use behind biometric or device
  password.

### Windows 11 - TPM 2.0 + Windows Hello

Every Windows 11 device has a TPM 2.0 (mandatory). Windows exposes
it via:

- **CNG (Cryptography Next Generation)** with the Platform Crypto
  Provider; keys live in the TPM, signed by an Endorsement Key.
- **NCrypt**: per-user key storage with TPM backing.
- **Windows Hello for Business**: biometric-gated TPM keys.
- **DPAPI-NG**: protect data with a key wrapped by the user's master
  key, ultimately rooted in the TPM.

### Linux - the gap

No standard. Options:

- **TPM 2.0** via tpm2-tss; usable but most Linux apps do not.
- **GNOME Keyring / KWallet**: software-only; encrypted by login
  password; no hardware backing.
- **Linux Secret Service** (D-Bus): the freedesktop.org standard.
  Underlying storage is keyring; security depends on it.
- **systemd's tpm2-pcrlock**: PCR-bound disk encryption; not for app
  keys.

Carbon's Linux story should be: prefer TPM 2.0 if available, fall
back to Secret Service, document the security degradation explicitly.

### Android - Keystore + StrongBox

- **Android Keystore System**: keys in a TEE (Trusty) or in StrongBox
  (a discrete security chip on Pixel and a few flagships). Key
  attestation via `KeyGenParameterSpec.setAttestationChallenge()`.
- **BiometricPrompt** to gate access.

### TEE and confidential computing

For server-side or enterprise scenarios:

- **Intel SGX** (deprecated for client, alive for server): enclaves.
  Side-channel history (cf. Foreshadow, ZombieLoad) tempers
  enthusiasm.
- **AMD SEV-SNP / Intel TDX** (server): VM-level confidential
  computing; relevant if Carbon ever runs a hosted variant.
- **Arm CCA / Realms** (emerging): the future on mobile-class CPUs.

## Implementation in Carbon

### Uniform Rust API

```rust
pub trait HardwareKeyStore {
    fn create_signing_key(&self, label: &str, policy: KeyPolicy)
        -> Result<KeyHandle, Error>;
    fn sign(&self, handle: &KeyHandle, msg: &[u8])
        -> Result<Signature, Error>;
    fn delete(&self, handle: &KeyHandle) -> Result<(), Error>;
    fn attest(&self, handle: &KeyHandle, challenge: &[u8])
        -> Result<Attestation, Error>;
}

pub struct KeyPolicy {
    pub algo: KeyAlgo,           // EcdsaP256 only by default
    pub require_user_present: bool,    // biometric/PIN
    pub bind_to_app: bool,             // refuse if process identity != creator
    pub bind_to_device: bool,
    pub allow_export: bool,            // never; default false
}
```

Implementations per platform (`MacKeychain`, `WindowsCng`,
`LinuxTpm2`, `LinuxSecretService`, `AndroidKeystore`). The host
selects the highest-security available at startup; the choice is
recorded and surfaced in the security UI.

### Key uses in Carbon

- App-bound encryption key for at-rest storage (`11-storage-encryption.md`).
- App identity key for plugin RPC mTLS, when a plugin is bound to a
  remote service.
- User credential keys (passkeys, WebAuthn-style) - already what the
  OS expects.
- Plugin signing identity for first-party plugins generated locally
  (development builds only).

### Secret material in memory

When the host has to handle key material temporarily (e.g. derived
session keys, decrypted data buffers):

- Use `secrecy::Secret<T>` from the start; never `Debug` it.
- Zeroize on drop with `zeroize::Zeroize`.
- Allocate sensitive buffers from `memfd_secret` (Linux 5.14+) when
  available - kernel-level memory excluded from process memory dumps
  and from any process besides the owner.
- On macOS, use `mlock`-equivalent (`MALLOC_NO_PROTECT`-style) for
  short-lived buffers; the OS does not have memfd_secret. There is
  no equivalent on Windows; reduce the duration the secret is in
  memory and audit the path.

### Attestation

For high-security flows (banking, enterprise SSO), Carbon can ship a
signed quote of its boot state and a key the relying party can
verify:

- macOS: App Attest produces an `attestation` object the relying
  party verifies against Apple's Anchor.
- Windows: TPM EK certificate + AIK quote.
- Android: Key Attestation produces a chain rooted in Google's CA.

Make this a capability (`hardware.attest`) and a typed handle.

## Costs

- Per-operation latency: TPMs are slow (~10-100 ms per ECDSA sign).
  The Secure Enclave is fast (sub-millisecond). Cache where the
  cryptographic context allows.
- API complexity: each platform's quirks. The uniform Rust API is
  ~2,000 lines of code per platform.
- UX: biometric prompts on every signature. Plan for it.

## Failure modes

- The TPM is on but disabled or owned by another process; the
  Carbon host falls back silently. Mitigation: surface the actual
  storage tier in the security UI; fail closed for high-security
  flows.
- Linux fallback to Secret Service when no TPM; user expects HW
  backing and does not get it. Mitigation: same as above.
- macOS Secure Enclave key tied to the user's iCloud Keychain; key
  appears on another device. Mitigation: do not request iCloud
  sync for app keys; use kSecAttrSynchronizable=false.
- Windows TPM 2.0 PCR cleared on firmware update; key becomes
  unusable. Mitigation: re-enrollment flow with a recovery code.
- A side-channel attack on the TEE (SGX history, Pluton history).
  Mitigation: defense in depth; don't rely on one barrier.

## Prior art

- *Apple Secure Enclave* - the canonical client-side HSM. ~10 years
  of production use.
- *Windows Hello for Business* - the enterprise-credential model;
  entirely TPM-rooted.
- *Android Keystore + StrongBox* - the mobile reference.
- *YubiKey / FIDO2* - removable hardware tokens; useful for power
  users.
- *AWS KMS, GCP Cloud KMS* - server-side equivalents; tangential.
- *LUKS / dm-crypt with TPM2* (systemd-cryptenroll) - the Linux
  equivalent.
- *Signal's Sealed Sender + secure value recovery* - hardware-rooted
  client crypto in production.
- *Passkeys* - the WebAuthn shape that Carbon should support natively.

## Concrete recommendations

1. Build a uniform `HardwareKeyStore` trait; ship implementations for
   macOS Keychain, Windows CNG, Linux TPM2 + Secret Service.
2. Use Secure Enclave for app identity and at-rest storage keys on
   macOS; require Windows 11 + TPM 2.0 on Windows.
3. Default key policy: ECDSA P-256, no export, app-bound, device-bound.
4. Use `memfd_secret` on Linux for any plaintext key material; treat
   the absence on macOS/Windows as a known degradation and minimise
   exposure window.
5. Surface the actual storage tier in the security UI; do not hide
   silent fallbacks.
