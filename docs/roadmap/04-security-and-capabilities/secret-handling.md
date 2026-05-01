# Secret handling

Secrets are the data that, once disclosed, cause real-world harm: API tokens, signing keys, OAuth refresh tokens, database credentials, biometric templates, encryption keys, license seeds. The discipline of secret handling isn't novel cryptography — it's making secret disclosure require deliberate action. The default is non-disclosure: a secret value can't be casually printed, can't be casually serialised, can't be casually copied into a `format!()` argument, and is zeroised when it goes out of scope.

This is a feature brief, not a research dossier. The mechanics are well-understood (`secrecy` crate, `zeroize` crate, OS keychains via `keyring-rs`); what carbon-native owes is the discipline to use them everywhere they apply, and the lints that catch the times someone forgets.

## What we're building toward

The structural property: **a secret value cannot, by construction, end up in a log line, a panic message, a serialised JSON envelope, an error wrapper, or a `Debug` printout.** Wrapping a secret in `Secret<T>` is the only way to hold it; the wrapper has no `Debug`, no `Display`, no `Serialize`. To read the inner value, you call `expose_secret()` — a method whose name is grep-able and whose use sites are all explicit. There's no path from "I have a token in a `String`" to "the token appears in a log" without someone deliberately calling `expose_secret()` and then formatting it into a log line, which they will not do because they will see the function name and the import and the lint warning.

The same property must hold across the FFI boundary. Plugin code in C, Zig, or Rust-with-unsafe must not be able to receive a secret as a raw byte buffer that can be casually `printf`'d. Cross-language secrets cross via opaque handles (capability-mediated APIs that hand secrets to plugins as ids, never as bytes), or — when raw access is genuinely needed — through a typed FFI shim that requires the plugin to declare a `secret_argument` capability and that drops the secret bytes from the calling thread immediately after the call returns.

Long-lived secrets (signing keys, refresh tokens, end-to-end encryption keys) don't live in process memory at all. They live in the OS keychain — Keychain on macOS, Credential Manager / DPAPI on Windows, Secret Service via D-Bus on Linux. A `keyring-rs` wrapper makes the three uniform from Rust, with a fallback to encrypted-on-disk storage when the keychain isn't available (containerised environments, headless servers, locked-down enterprise contexts).

## What we're not building

We are not implementing `memfd_secret` page-locking for v1. The mitigation it provides (kernel-enforced unswappable pages for the highest-value secrets) is real but uncommon, requires Linux 5.14+, and has friction across cross-platform code. The triage punted it; we punt it too. It can come back as a v1.x or v2 feature for high-security tiers.

We are not implementing constant-time comparison for arbitrary secret values. We use `subtle::ConstantTimeEq` for the specific places it matters — comparing an HMAC tag to a candidate, comparing a license-key hash — and rely on the underlying crypto crate (`ring`, `aws-lc-rs`) to handle constant-time internally for ed25519 / x25519 / poly1305. We don't sprinkle constant-time semantics through application code.

We are not implementing custom panic-string scrubbers. The doc-suggested "panic hook that scrubs entropy-detected high-entropy strings from panic messages" (`features/security/19-secrets-handling.md§Format-string and panic safety`) is an entropy-heuristic filter that is going to false-positive on UUIDs, base64 image data, and minified JS, and false-negative on low-entropy human-readable secrets (master passwords). The right defense is structural: don't have secrets in `Debug`-able locations to begin with. The `Secret<T>` type achieves this.

We are not encrypting per-record stored data ("crypto-shred for individual user records"). That's a feature-search problem from `features/security/11-storage-encryption.md`; carbon-native has no user-data API yet. When/if we add SQLite as a plugin (`carbon-sql`), per-record encryption is something the storage plugin can opt into; it's not a kernel-level concern.

## What ships

Three things, in three layers.

### Layer 1: the `Secret<T>` type and `zeroize` discipline

We adopt the `secrecy` crate as the canonical wrapper. `Secret<T>` requires `T: Zeroize`; the wrapper deliberately implements no `Debug`, no `Display`, no `Serialize`. To read the inner value, code calls `secret.expose_secret()`, which returns `&T` (a reference, not a clone). Drop zeroises.

We also adopt `zeroize::Zeroizing<T>` for transient buffers — function-local temporaries that hold secret material during arithmetic (HMAC outputs, derived subkeys). `Zeroizing<T>` is a smaller wrapper that doesn't fight `Debug` (because the value is so transient nothing can log it before it's zeroised), but does guarantee the buffer is overwritten on drop. This is the secrecy/Zeroizing split the upstream documentation recommends; we adopt it.

For known-size secrets (32-byte ed25519 keys, 16-byte AES keys), prefer fixed-size arrays (`[u8; 32]`) inside the `Secret<T>` rather than `Vec<u8>`. The reason: `Vec<u8>::push` past capacity copies the buffer to a newly allocated region and frees the old one *without* zeroising the old contents. Fixed-size arrays don't reallocate, so the only buffer that holds the secret is the one we control. For variable-size secrets, use `secrecy::SecretBox<T>` which heap-allocates with explicit alignment and never reallocates.

The clippy machinery enforces three rules:

- A struct field of type `Secret<T>` (or any field whose type contains `Secret`) makes the struct fail to derive `Debug`. The custom clippy lint or `disallowed-methods` config catches `#[derive(Debug)]` on a struct containing a secret type.
- A struct field of type `Secret<T>` makes the struct fail to derive `Serialize`. Same mechanism.
- Heuristic field names — `password`, `token`, `secret`, `apikey`, `api_key`, `private_key`, `signing_key` — that are *not* wrapped in `Secret<T>` are flagged. This is an imperfect heuristic, but cheap, and catches the obvious case where someone declared `pub password: String`.

These lints are CI-blocking. A PR that adds `#[derive(Debug)] struct Config { token: String, ... }` fails CI; the developer either renames the field, wraps it in `Secret`, or argues the lint is wrong (and goes through the lint-allowlist process, which requires a security-WG signoff).

### Layer 2: OS keychain integration

For long-lived secrets, the storage is the OS keychain, accessed through `keyring-rs`. The crate is mature and uniform across the three platforms (it falls back to `secret-service` on Linux, `Credential Manager` / `BCryptOpenStorageProvider(MS_NCRYPT_PROVIDER)` on Windows, `Security.framework` on macOS).

The carbon-native API surface for the keychain is intentionally narrow. There's a single high-level function, `carbon_keychain::store(key, secret)` and `carbon_keychain::load(key) -> Secret<Vec<u8>>`, with the loaded secret already wrapped. Plugin authors don't write keychain code directly; they declare a `keychain.read: keys=["my-app-token"]` or `keychain.write: keys=[...]` capability, and the runtime mediates. This means the lockfile records every keychain interaction at the capability layer; we never end up with a plugin that secretly reads `my_app_master_key` because it could.

Keychain entries are scoped by app + key name. The app's keychain namespace is `com.carbon-native.<app-bundle-id>`; key names live within that. Two different carbon-native apps can each store their own `oauth_token` without collision. A plugin doesn't get cross-app keychain access; the keychain capability is scoped to the loaded app's namespace.

Fallback storage when the keychain is unavailable (containerised CI, headless Linux without `secret-service`): an encrypted file at `$XDG_CONFIG_HOME/carbon-native/<app>/keys.encrypted`, with `0600` permissions, encrypted with a key derived from a per-app machine-bound seed. The fallback is deliberately less secure than the keychain; it's documented as a degradation, and `carbon doctor` flags it. Production deployments are expected to have the keychain available.

### Layer 3: secret-aware error types

Errors are the most common leak vector. A `std::io::Error` from an HTTP request can stringify with the URL including a bearer token in a query string. A `serde_json::Error` can include a snippet of the input. A library error can carry a debug-print of the input that triggered it.

The discipline: third-party error types never `?`-propagate across module boundaries. Every module that wraps a third-party error converts it to a Carbon error type whose `Display` is hand-written and *never* embeds the underlying request data. The wrapping is mandatory; clippy's `result_large_err` plus a custom lint that bans `From<reqwest::Error>` outside the network module enforces.

The error types themselves derive `Debug`, but the debug output excludes any field that could carry an upstream payload. For example, an HTTP error wrapper carries the URL host and the status code, but not the path-and-query (which can have tokens) and not the response body (which can have anything). The `Display` output is similarly redacted.

For panic propagation: we use `panic = "abort"` in release builds, which produces minimal output. Backtraces are off by default (`RUST_BACKTRACE` must be explicitly enabled). Coredumps are suppressed with `setrlimit(RLIMIT_CORE, 0)` at startup on Unix and the equivalent on Windows. The principle: "in release, when something blows up, we don't want a 50 MB coredump in `/var/crash` containing the user's tokens." Crash reporting in v1.x uses Crashpad-style minidumps with explicit redaction, not raw coredumps.

## Environment variables: not a secrets store

Environment variables are visible to every child process, leak into crash dumps, are listed by every process inspector, and persist in the spawn environment of any process the app forks. The standard pattern of `MY_API_KEY=...` is the single biggest source of accidental disclosure in modern software (the source material flags it explicitly in `features/security/19-secrets-handling.md`).

Carbon-native's stance: secrets do not come from environment variables. The configuration system reads secret values from one of:

1. The OS keychain (preferred path).
2. The encrypted-on-disk fallback when keychain is unavailable.
3. An interactive prompt at startup for terminal apps (`--ask` flag).

Plain env vars are accepted only with a `--insecure-env` opt-in flag. The flag emits a warning on every launch, prints the env-var names being read (so the user knows what's exposed), and is documented as "for development convenience only." Production builds — release configurations from `carbon build --release` — refuse to accept the flag at all. There's a small ergonomic loss for development workflows that lean on `.env` files; the right answer for those is "use the keychain, or use the `--ask` prompt, or use `--insecure-env` in the `carbon dev` invocation but not in production."

This stance means a developer migrating from a Tauri or Electron app, where `process.env.API_KEY` is the standard pattern, will hit friction. We document the migration: write a `carbon migrate keychain` flow that walks the user through moving env-var secrets to the keychain. The friction is deliberate; the env-var pattern is the documented anti-pattern.

## Across the FFI boundary

Plugins receive secrets as opaque handles, not as bytes. The capability `keychain.read: keys=["my-token"]` resolves at runtime to a `SecretHandle(u32)`; the plugin uses this handle to call into host APIs that need the secret (signing a request, computing an HMAC). The host evaluates the operation on the secret without ever giving the plugin the raw bytes. This is the same pattern as `features/security/01-capability-model.md`'s "the capability *is* the resource" — the plugin holds an authority, not the underlying value.

When a plugin genuinely needs raw bytes (rare; the canonical case is a plugin implementing a custom signing scheme), the `secret_argument` capability is the gate. The plugin declares it; the lockfile shows it; the user grants it deliberately. The bytes are passed via a `SecretBuf` typed FFI argument that wraps `Secret<Vec<u8>>` on the Rust side and a fixed-layout `{ ptr, len, len_max }` struct on the C-ABI side. The buffer is zeroised by the host immediately after the FFI call returns, regardless of what the plugin did with it. The plugin is documented to *not* copy the bytes; if it does, the leakage is the plugin's responsibility, not the host's.

Plugins don't have keychain access on their own. The host mediates. A plugin that wants to store a secret in the keychain calls a host API that takes the secret and the key name; the host writes to the keychain. The plugin never has a `keyring` handle; it has a capability that authorises calling the host API. This means the user can audit plugin keychain access through the lockfile.

## Format-string and panic safety

Rust panics print `Debug` output of the arguments to expressions that fail. A secret in scope when a panic occurs can leak through this path. The defenses, in order:

- The `Secret<T>` type doesn't derive `Debug`, so a panic on an expression involving it produces "Secret<...>" rather than the underlying value. Structural fix.
- Panic = abort in release. Less debug output overall, fewer paths to leak.
- Backtraces opt-in. The default release build doesn't capture symbolicated backtraces, so even if a panic message includes a Debug-printed value, it doesn't have a stack trace showing locals.
- Coredumps suppressed. `setrlimit(RLIMIT_CORE, 0)` on Unix; the equivalent on Windows.

The thing we deliberately do not ship: an "entropy-detecting panic-message scrubber" that tries to redact high-entropy strings from panic output before they leave the process. The heuristic is unreliable (false-positives on UUIDs and image base64; false-negatives on low-entropy passwords), and shipping it would let developers feel like they've solved the problem when they haven't. The fix is structural: don't have secrets where they can be `Debug`-printed.

## Costs

The runtime cost is negligible. `Secret<T>` is a single pointer or value indirection; `expose_secret()` is a pointer return. `zeroize` on drop is a `volatile` write that the optimiser can't remove, costing maybe 10 ns per dropped secret. Keychain reads are 0.1–2 ms (the slow ones involve OS UI for biometric authentication, which is fine because they're user-initiated). HKDF derivation is 1–2 µs.

The engineering cost is the discipline: every developer must know to wrap secrets, every code review must check for raw `String` where a secret should be, every new dependency that produces error types must be wrapped. Lints close most of the gap; the rest is culture. Total work for v1: ~1 week to set up the lints, ~2 weeks to migrate existing code (the plugin-author identity check, the updater key, the dev-server token), ~1 week to wire the keychain integration, ~3 days to ship `--insecure-env` and the migration tooling. Total ~4 weeks.

## Failure modes

**Logged-before-wrapped.** A field starts as `String`, gets logged in early code, later becomes `Secret<String>`. The historical log line stays in the logs forever. Mitigation: at every release, audit the log files in production for high-entropy patterns. Lint catches the type, not the history.

**Cloned into Vec growth.** `Vec<u8>::push` past capacity copies the buffer; the old buffer is freed without zeroing. Mitigation: fixed-size arrays for known-size secrets (`[u8; 32]`); `secrecy::SecretBox` for variable-size.

**Backtraces capture local secrets.** Symbolicated backtraces in panic handlers show local variables on some platforms. Mitigation: strip symbols in release; backtraces opt-in.

**Coredumps.** `SIGSEGV` produces a coredump containing all process memory, secrets included. Mitigation: `setrlimit(RLIMIT_CORE, 0)` at startup; on macOS, `setrlimit` plus a Mach exception handler. Document that crash reporting in v1.x uses minidumps with redaction, not coredumps.

**Plugins leaking host secrets.** A plugin that gets a secret can in principle log it, send it over the network, store it. Mitigation: capability-typed APIs hand secrets to plugins as opaque handles, never as bytes. The `secret_argument` capability, when used, is loud in the lockfile. The runtime can't stop a plugin that explicitly requests `secret_argument` *and* `net.http` from posting the secret to an attacker — but the lockfile makes that combination visible at review time.

**Keychain unavailable.** Headless Linux without `secret-service`, locked-down corporate Windows. Mitigation: encrypted-fallback file, documented as degraded, flagged in `carbon doctor`.

**Developer ergonomics around `expose_secret()`.** It's verbose; developers will be tempted to bypass by `clone()`-ing the inner value into a plain String. Mitigation: clippy lint that flags `secret.expose_secret().clone()` patterns; doc clear examples of the right idioms (`secret.expose_secret().as_bytes()` is fine; `let copy = secret.expose_secret().to_owned()` is a smell).

## What v1.0 success looks like

Every piece of secret material in the carbon-native codebase — the developer signing key for plugins, the OAuth refresh token an example app uses, the updater root key, anything labeled "key" or "token" or "secret" — is wrapped in `Secret<T>`. The clippy machinery is in CI and fails PRs that introduce un-wrapped secrets. The `keyring-rs` integration ships with a uniform API across Mac/Windows/Linux. Apps that want OAuth flows have a documented pattern: store refresh tokens in keychain, derive session keys via HKDF, drop session keys promptly. The dev-only `--insecure-env` flag exists, prints a warning, and is rejected by release builds. `carbon doctor` reports keychain availability and the presence of an encrypted fallback.

We don't claim "all secrets are perfectly handled forever." We claim *structural*: the type system makes accidental disclosure require deliberate action, and the lints catch the times someone forgets. The discipline scales with the codebase; new code naturally lands in the right shape.

## Open sub-questions

1. **Does carbon-native ship a "secret rotation" CLI?** A `carbon secret rotate <key>` that re-derives a session key from the master, updates downstream services, and zeroes out the old. Probably v1.x; v1 ships the storage primitives without the rotation tooling.
2. **What's the policy for env-var secrets in CI?** CI machines often inject secrets via env vars (signing-key passwords, registry tokens). We accept env-var secrets in CI (where the threat model is different — the runner is ephemeral, ATM key has limited lifetime), but document the pattern explicitly and don't generalise it to production.
3. **Do we ship `mlock` / `VirtualLock` for the kernel-resident secret material?** Probably yes for the few specific keys that live in process memory long-term (the updater verification key, the plugin signature verification key). But it's a small scope, not a global "everything `Secret` is mlocked" policy. v1 ships the limited mlock; v1.x considers `memfd_secret` for Linux 5.14+.
4. **How do plugin authors handle their own secrets (e.g., a database connection string for a plugin's internal use)?** Probably the plugin gets a `keychain.read: keys=[plugin-private-namespace]` capability; the plugin's secrets live in the keychain under its own namespace. Documented as a plugin-author best practice.
5. **Compliance flags (FIPS, Common Criteria) for crypto primitives.** `aws-lc-rs` ships FIPS 140-3 validation; `ring` does not. Some enterprise customers will need FIPS. v1 ships `ring`; v1.x exposes a `aws-lc-rs` build feature for FIPS deployments. Not a v1 deliverable.
