# 19 - Secrets Handling

## What it is

Secrets are bits of data that, once disclosed, cause real-world harm:
keys, tokens, passwords, session cookies, refresh tokens, biometric
templates, end-to-end encryption keys, license seeds. The discipline of
secrets handling is the practice of designing APIs so that exposing a
secret takes deliberate action; the default is non-disclosure.

The standard failure modes are all the same: a secret in an environment
variable is read by another process or by a logger; a secret in a heap
buffer is left in memory after free and turns up in a crash dump; a
secret accidentally derives `Debug` and ends up in a panic message
posted to a bug tracker; a secret is `Display`ed into a UI element and
captured by a screenshot. None of these are sophisticated attacks. All
of them ship every week.

## Threat model

- **Logger/printf attacker**: a developer who logs `format!("{:?}",
  config)` and the config contains a secret.
- **Heap-scraping attacker**: another process, or a memory dump
  produced by the kernel on crash, containing freed-but-not-zeroed
  secret material.
- **Swap-file attacker**: a laptop suspends to disk, the unencrypted
  page contains a key.
- **Coworker peering at a screen**: a secret rendered to UI by
  accident.
- **Future-self with a debugger**: the developer themselves, six
  months later, wondering what the bug is and pretty-printing a
  struct that exposes the field.

## What changes the landscape

Most secret-handling code in real-world Rust applications is one
`String` field deep, with no special treatment. Industry leaders have
the right pattern (`secrecy` crate, `zeroize` crate, OS keystore
integration), but adoption is uneven.

Carbon should standardise on a single secret-handling type and forbid
free-form secret material throughout the codebase. The cost is one
clippy lint and a small amount of friction at API boundaries; the
payoff is that an entire class of bugs becomes statically impossible.

## Implementation in Carbon

### The `Secret<T>` newtype

```rust
pub struct Secret<T: Zeroize>(T);

impl<T: Zeroize> Secret<T> {
    pub fn new(t: T) -> Self { Self(t) }
    pub fn expose(&self) -> &T { &self.0 }
}

impl<T: Zeroize> Drop for Secret<T> {
    fn drop(&mut self) { self.0.zeroize(); }
}

// Critically: NO Debug, NO Display, NO Serialize impls.
```

Use the `secrecy` crate as the canonical implementation; do not
hand-roll. `secrecy::Secret<T>` has the additional property that the
inner value can only be reached via `ExposeSecret::expose_secret()`,
making every disclosure site grep-able.

A clippy lint (custom or via `disallowed-methods`) bans `format!` and
`println!` with arguments of secret types. CI fails on:

- `Debug` derive on a struct containing `Secret`
- `Serialize` derive on the same
- Any direct `String` field named `password`, `token`, `key`, `secret`,
  or `apikey` that is not wrapped

The last is a heuristic but cheap. Nominal-typing the rest is the real
defence.

### Zeroizing on drop

Every secret type implements `Zeroize` from the `zeroize` crate.
On `Drop`, the buffer is overwritten with zeros under a memory fence
that the optimiser cannot remove (`ZeroizeOnDrop` derives this).

This is necessary but not sufficient. The buffer may already have been
copied: by `Vec` reallocation, by `String::push` triggering a grow, by
`clone()`. Mitigations:

- Pre-allocate fixed-size containers: `[u8; 32]` for keys, not `Vec<u8>`.
- Use `secrecy::SecretBox<T>` which heap-allocates with explicit
  alignment and never reallocates.
- Use `zeroize::Zeroizing<T>` for transient buffers in arithmetic
  (e.g., the result of an HMAC).

### Locked memory

By default, Linux can swap any page to disk. macOS and Windows can
hibernate the entire address space. Either operation writes plaintext
secret material to durable storage where it lives for an unknown
period.

The mitigation is page locking. Three primitives:

- `mlock(2)` on Linux/macOS: prevents swap. Requires
  `CAP_IPC_LOCK` or sufficient `RLIMIT_MEMLOCK`. Modern desktop kernels
  give every process 64 MiB of locked memory baseline; ample for
  secrets.
- `VirtualLock` on Windows: equivalent.
- `memfd_secret` on Linux 5.14+: a file descriptor backing memory that
  is not visible to any other process and not swappable, enforced by
  the kernel. Stronger than `mlock`. Use for the highest-value secrets
  (master keys, decrypted keystore content).

A `LockedSecret<T>` wrapper that combines `Secret<T>` with `mlock`/
`VirtualLock` is the right abstraction for keys that the runtime
holds for more than a frame.

### Hardware-backed storage

For long-lived secrets (signing keys, long-term tokens, biometric
templates), don't keep them in process memory at all. Delegate to the
OS keystore:

| Platform | Keystore | API |
|---|---|---|
| macOS | Keychain (with Secure Enclave for Touch ID gated keys) | `Security.framework`; pass `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`, `kSecAttrSynchronizable=false` |
| iOS | Keychain | Same; `kSecAttrAccessControl` with `.biometryCurrentSet` for re-enrolment refusal |
| Windows | Credential Manager + DPAPI; TPM via NCrypt | `wincred.h`, `BCryptOpenStorageProvider(MS_NCRYPT_PROVIDER)` |
| Linux | Secret Service via D-Bus (gnome-keyring, KWallet); TPM 2.0 via tpm2-tss | `libsecret-1`; tpm2-tss for device-bound keys |
| Android | Android Keystore + StrongBox | `KeyStore.getInstance("AndroidKeyStore")` |

Default Carbon behaviour: any secret meant to survive process restart
is stored in the OS keystore. Process memory only holds short-lived
copies, scrubbed promptly.

### Environment variables and the configuration layer

Environment variables are *not* a secrets store. They are visible to
every child process, leak into crash dumps, and are listed by every
process inspector. The standard pattern of `MY_API_KEY=...` is the
single biggest source of accidental disclosure in modern software.

Carbon's configuration system reads secret values from one of:

1. The OS keystore (preferred).
2. A file on disk encrypted with a key derived from a hardware-backed
   master, with `0600` permissions on Unix and equivalent ACLs on
   Windows.
3. A `--ask` flag that prompts the user at startup (terminal apps).

Plain env vars are accepted only with a `--insecure-env` opt-in flag
that emits a warning every launch.

### Format-string and panic safety

Rust's panic machinery prints `Debug` representations of arguments to
expressions that fail. A secret in scope when a panic occurs can leak.
Mitigations:

- Refuse `Debug` on secrets (the type system handles this if `Debug`
  is not derived).
- Configure a panic hook that scrubs the panic message of any string
  matching common secret patterns (entropy threshold heuristic over
  printable strings).
- Use `panic = "abort"` in release; the abort path doesn't print as
  much.
- Disable backtrace capture by default in release; require a flag
  (`RUST_BACKTRACE=1`) that the user opts into.

### Secret-aware error types

Errors are the most common leak vector. A `std::io::Error` from an
HTTP client may stringify to include the URL with the bearer token in
the query string. A `serde_json::Error` may include a snippet of the
input. Mitigations:

- Wrap third-party errors in a Carbon error type whose `Display` is
  hand-written and never includes the underlying input.
- Forbid `?`-propagating raw `reqwest::Error` etc. across module
  boundaries; convert at the call site.
- Run a fuzzer that produces error values and grep for entropy.

### Ephemeral secret derivation

For session keys and short-lived tokens, derive rather than store:

- Master key in the OS keystore (touched only when needed).
- Per-session key derived via HKDF-SHA256 with a per-session salt.
- Per-message subkeys derived via HKDF from the session key.
- Subkeys live for one operation, then drop and zeroize.

This minimises the attack window: at any given moment most key
material is hardware-rooted and inaccessible.

## Costs

A `Secret<T>` indirection costs one pointer dereference. `mlock`
costs a syscall (~1 microsecond) plus a small allocator-level
penalty for not being able to coalesce locked pages. OS keystore
operations are 0.1-2 ms per call (the slow ones involve UI for
biometric authentication, which is fine). HKDF derivation is 1-2
microseconds. None of this matters at typical access rates.

The real cost is engineering discipline: every developer must know to
use the secret types, every code review must check for raw `String`
where a secret should be wrapped. Lints close most of the gap; the
rest is culture.

## Failure modes

- **Logged before wrapped**. A field starts as `String`, gets logged,
  later becomes `Secret<String>`. The log line stays. Mitigation:
  audit logs at every release; lint catches the type but not the
  history.
- **Cloned into Vec growth**. `Vec<u8>::push` past capacity copies the
  buffer; the old buffer is freed without zeroing. Mitigation:
  fixed-size arrays for known-size secrets; `secrecy::SecretBox` for
  variable-size.
- **Backtraces capture local secrets**. Symbolicated backtraces in
  panic handlers can show local variables on some platforms.
  Mitigation: strip symbols in release; disable backtrace by default.
- **Coredumps**. A `SIGSEGV` produces a coredump that contains all of
  process memory. Mitigation: `setrlimit(RLIMIT_CORE, 0)` at startup;
  on macOS, `setrlimit` plus a Mach exception handler.
- **Plugins leaking host secrets**. A plugin that gets a secret can
  log it, send it over the network, or store it. Mitigation:
  capability-typed APIs that hand secrets to plugins as opaque
  handles, never as bytes.

## Prior art

- **secrecy crate**: the de facto Rust standard. Use it.
- **zeroize crate**: same author; canonical zeroising.
- **Apple Keychain**: the industry's best-documented secure keystore.
- **Mozilla NSS**: long history of designing around the constraints.
- **AWS KMS / GCP KMS / Azure Key Vault**: server-side, but their
  envelope-encryption pattern is the right model for offline tools too.
- **Signal's libsignal**: HKDF-based derivation done correctly under
  real adversarial conditions.
