# 11 - Storage Encryption

## What it is

Carbon apps store data: cached assets, app state, user files,
secrets, the JS bytecode bundle. Some of this is sensitive (auth
tokens, user content, plugin-handled PII), some is not (cached fonts,
public assets). At-rest encryption protects the sensitive bits when
the device is offline, lost, or stolen. The "encrypt with what key"
question is the entire game.

## Threat model

- **Device theft**: laptop stolen, attacker has physical disk access.
- **Cold boot / DMA**: laptop suspended; attacker gets RAM contents
  with frozen-DRAM tricks or PCIe DMA via Thunderbolt.
- **Multi-user machine**: another user on the same machine reads
  the Carbon app's storage directory.
- **Malicious app on the same machine**: another process tries to
  read Carbon's storage.
- **Forensic recovery**: an attacker undeletes data from a sold or
  discarded drive.

## Why it changes the landscape

Most desktop apps assume the OS does FDE and call it a day. FDE
helps with device theft when the disk is at rest, does nothing when
the user is logged in, and does nothing for cross-app exfiltration.
Carbon should encrypt sensitive data at the app layer with a key
bound to the OS keystore so other apps cannot read it even at full
runtime privilege.

## Implementation in Carbon

### Layered model

| Layer | Mechanism | Threat covered |
|---|---|---|
| 0: filesystem | OS FDE (FileVault, BitLocker, LUKS) | device-at-rest theft |
| 1: per-user | OS keychain wraps app key | cross-user read |
| 2: per-app | app key derived from OS-bound key, sealed to app identity | cross-app read |
| 3: per-record | sensitive records encrypted with separate keys | bulk-leak limited blast radius |
| 4: per-session | ephemeral keys for in-flight buffers | cold-boot |

The interesting layer is 2 and 3. Layer 0 is assumed; layer 1 is
free if you use the OS keystore correctly.

### Layer 2 - app-bound key

A long-lived key, generated at first run, stored in the OS keystore
bound to the app's signing identity:

- macOS: Keychain item with `kSecAttrAccessGroup` set to the app's
  team-id-bound access group; `kSecAttrTokenIDSecureEnclave` if the
  key is ECDSA P-256 (for derivation, not bulk encryption).
- Windows: DPAPI-NG with `LOCAL_USER` SID and an app-specific
  protector descriptor; or NCrypt key in the TPM.
- Linux: Secret Service item with the app's well-known label, schema
  signed; fallback to a file in `$XDG_DATA_HOME` encrypted with a
  TPM-derived key.

Encryption is AES-256-GCM with a per-record nonce. The app key is
~96 bytes (master + IV salt + auth salt) and is loaded once at
startup.

### Layer 3 - per-record keys

For high-sensitivity data, derive a per-record key from the app key
+ a per-record salt + a context tag. HKDF-SHA256. Encrypt the record
with the derived key; store only the salt and the ciphertext.

Why bother: a partial leak (one corrupted record, one buggy export
path) reveals one record, not the entire database.

### Schema

The Carbon storage API surface should look like:

```rust
pub trait Storage {
    fn open(path: ScopedPath) -> Result<Storage, Error>;
    fn put(&self, key: &str, value: &[u8], policy: StoragePolicy)
        -> Result<(), Error>;
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, Error>;
    fn delete(&self, key: &str) -> Result<(), Error>;
    fn drop_all(&self) -> Result<(), Error>;
}

pub struct StoragePolicy {
    pub sensitivity: Sensitivity, // Public | Sensitive | Secret
    pub durability: Durability,   // Cache | Persistent
    pub bind_to_user_present: bool,
}
```

`Sensitive` triggers layer 2 encryption; `Secret` triggers layer 3 +
biometric gate.

### Forward secrecy and rotation

The app key rotates on a schedule (e.g. every 90 days) and on
events (user changes password, OS keystore re-derives). Rotation
re-wraps the existing data with the new key in a background task,
or stores key versions and lazily re-keys on access. The latter is
simpler and survives crashes.

Stored cipher state always includes:

- Algorithm and version (so a future migration is unambiguous).
- Key id (so the right key version is found).
- Nonce and tag.

### Secure deletion

`Storage::delete` overwrites the slot with random bytes before
unlinking. On SSDs this does not reliably scrub - the wear-leveler
may keep a copy. Mitigation:

- Issue `TRIM` (`fstrim`) when supported.
- For genuinely sensitive data, never write it unencrypted in the
  first place; deletion is then equivalent to deleting the key.
- Crypto-shredding: the per-record key approach already enables this
  - delete the record by deleting its salt; the ciphertext is
  unrecoverable.

### Anti-forensics tradeoffs

Forensic-resistant deletion is hard on modern storage; the right
approach is "never store sensitive plaintext, encrypt with a key
the user controls, and shred the key." Carbon's per-record key model
makes this natural.

### FDE assumptions

Carbon should detect at startup whether the device has FDE enabled
and surface the result in the security UI. On macOS: `fdesetup
status`. On Windows 11 BitLocker: `manage-bde -status`. On Linux:
trickier; check `/proc/cmdline` for cryptroot or use
`lsblk -o NAME,FSTYPE` and look for `crypto_LUKS`.

If FDE is off, downgrade the security UI accordingly and document
the threat model the user is now in.

### Cache vs persistent

Cache data goes in the OS-defined cache directory (~/Library/Caches,
%LocalAppData%\..\Cache, ~/.cache). The OS may evict it. Encrypt
sensitive cached data the same way; do not rely on the directory
being purged.

Persistent data goes in the app data directory; encrypt by default.

### TOCTOU and path resolution

Storage paths are resolved through the capability handle (see
`01-capability-model.md`); never re-derived from caller-supplied
strings. `O_NOFOLLOW` on Unix; `FILE_FLAG_OPEN_REPARSE_POINT` on
Windows. Refuse to open a path whose canonical form leaves the
scoped root.

## Costs

- AES-256-GCM with hardware acceleration: 1-3 GB/s on modern x86 and
  Apple Silicon. Negligible for typical app data.
- Per-record key derivation: ~5 us per record; cache derived keys
  for the session.
- Storage overhead: ~28 bytes per record (nonce, tag, key id).
- Boot-time cost: ~50 ms to unlock the app key from the keystore.

## Failure modes

- The OS keystore is wiped (user reinstalled the OS). Carbon's
  encrypted data is now unrecoverable. Mitigation: clear UX -
  "encrypted data, sign in to decrypt" - and an explicit recovery
  flow that re-syncs from a server-side backup if the user opts in.
- The app key is wrapped to a Secure Enclave; the SEP fails. Same
  outcome. Mitigation: detect SE failures and warn before they get
  to a write.
- A plugin in tier 0/1 reads the app key from host memory.
  Mitigation: `secrecy::Secret`, zeroize, minimise window of plaintext.
- Cross-process attack via Windows DPAPI: another app under the
  same user SID can call DPAPI to unprotect Carbon's data.
  Mitigation: use NCrypt with a TPM-bound key instead of plain
  DPAPI; bind to the app identity.

## Prior art

- *iOS Data Protection* - per-file keys, hardware AES, four
  protection classes. The reference shape.
- *Android File-Based Encryption (FBE)* - per-user keys, per-file
  keys, similar shape.
- *macOS FileVault 2* - FDE with Secure Enclave-bound key.
- *Windows BitLocker* - FDE with TPM-bound key.
- *LUKS2* + systemd-cryptenroll - Linux FDE with TPM2 binding.
- *Signal's at-rest encryption* - SQLCipher with a key derived from
  user passphrase + biometric. The shape Carbon should match for
  per-record encryption.
- *eXtended File System (XFS) v5 with reflink* - relevant for
  crypto-shredding via key removal + COW.
- *Veracrypt / Cryptsetup* - the open-source FDE references.

## Concrete recommendations

1. Encrypt every Sensitive/Secret record at rest with a per-record
   key derived from an OS-keystore-wrapped app key.
2. Crypto-shred for deletion; do not rely on filesystem `unlink`.
3. Detect FDE state at startup; surface in the security UI.
4. Path resolution through capability handles only; refuse to open
   paths whose canonical form escapes the scoped root.
5. Rotate keys on schedule and on identity-changing events.
