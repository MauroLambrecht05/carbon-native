# Signing and trust

A plugin is bytes that the host turns into running code. Between the plugin author's machine and the user's machine, those bytes can be modified. They can be substituted entirely. They can be replaced with an older version that has a known vulnerability. They can be served from a domain that looks right but isn't. The signing-and-trust story is the chain of evidence that lets the host say "these bytes are exactly what `carbon-org` published as `carbon-clipboard 1.2.4`, and the user has previously authorised `carbon-org` to ship plugins to this app."

If we get this wrong, the rest of the security story doesn't matter. Capability gating, loader hardening, sandboxing — all of those defend the user from a *plugin's* misbehaviour. None of them defend the user from a plugin that wasn't supposed to be there in the first place. Signing is what closes the door.

This is a feature brief. The shape of v1.0 signing is mostly determined: ed25519 signature in a sidecar `.sig` file (or `.carbon_sig` ELF/Mach-O/PE section if we go embedded), sha256 against the lockfile, anti-rollback counter in the OS keychain, publisher keys declared in `carbon.toml [publishers]` with a system trust-store fallback. The questions are operational: how the publisher key is provisioned, how revocation works, what happens at install time vs at every load, how the trust-store UX surfaces when the user adds a new publisher.

The v1.0 design intentionally does *not* go through Sigstore, TUF, certificate-transparency logs, or any of the heavyweight supply-chain frameworks. Those have real value at npm-or-crates.io scale; at v1.0's plugin-ecosystem scale (the four reference plugins plus a handful of early-adopter third parties), they are over-engineering. We design for the lightweight world and document what we'd change to enter the heavyweight one if Carbon's ecosystem ever needs it.

This brief cross-references `04-security-and-capabilities/code-signing-strategy.md` (the broader signing-strategy decision for app binaries) and `09-distribution-and-updater/code-signing-cloud-hsm.md` (where the publisher key actually lives — laptop, YubiKey, or cloud HSM). Both of those files cover concerns adjacent to plugin signing; this file is specifically about the plugin-author-to-end-user trust chain.

## What gets signed and why

The unit of signing is the plugin bundle from `distribution-format.md` — the signed tar (option A) containing the manifest plus per-platform binaries. Everything in the tar is hashed; the publisher signs the hash; the user's host verifies the signature before loading anything.

Concretely, the bundle layout from `distribution-format.md`:

```
carbon-clipboard-1.2.4.tar
├── plugin.toml
├── linux-x86_64.so
├── linux-aarch64.so
├── macos-aarch64.dylib
├── macos-x86_64.dylib
├── windows-x86_64.dll
├── README.md
└── LICENSE
```

The signing process:

1. Compute `sha256(carbon-clipboard-1.2.4.tar)` — a single hash over the entire tar's bytes. 32 bytes.
2. Sign that hash with the publisher's ed25519 private key. ed25519 signatures are 64 bytes.
3. Emit a sidecar `carbon-clipboard-1.2.4.tar.sig` containing the signature in `minisign` format (or compatible). About 100 bytes including the format's header and the publisher key fingerprint.

The verification process, on the user's machine when `carbon plugin add` runs:

1. Fetch both the `.tar` and the `.tar.sig`.
2. Read the publisher key fingerprint from the `.sig`.
3. Look up the corresponding public key in `carbon.toml [publishers]` or in the system trust store at `~/.carbon/publishers/`.
4. Verify the ed25519 signature over `sha256(tar)`.
5. If verification succeeds, write the lockfile entry recording the URL, sha256, signature, publisher, and ABI version.
6. Refuse the install if any of the above fails. Print a structured error explaining which check failed.

At every subsequent host startup, before `dlopen` of any plugin DLL extracted from the tar:

1. Read the lockfile entry for this plugin. It records the expected sha256 and signature.
2. Compute the sha256 of the on-disk plugin file. (Or of the cached tar; depends on whether we re-verify per-file or once per tar.)
3. Compare to the lockfile's sha256. Mismatch → refuse to load with a structured error.
4. Verify the lockfile's signature against the publisher key. (Cheap — about 50 µs per verification on modern hardware. Done on every load because cosmic-ray bit flips and disk corruption are real, and the cost is invisible.)
5. Anti-rollback counter check (next section).
6. Only then proceed to `LoadLibraryExW` / `dlopen`.

The dual checks (at-install and at-load) defend different things. At-install proves provenance: "this is the plugin the user asked for, signed by the publisher they trust." At-load defends against tampering after install: "the file on disk hasn't been replaced since we wrote the lockfile."

## Why ed25519 and not RSA, ECDSA, or Sigstore

ed25519 is the simplest signature primitive that's also fast, small, and modern. It's the right default for new code:

- Signatures are 64 bytes; RSA-3072 signatures are 384 bytes. Smaller signatures reduce the manifest's footprint and make low-bandwidth distribution easier.
- Verification is roughly 100k operations per second on a modern CPU; RSA-3072 is ~1k/s. Per-load verification is unmeasurable for ed25519; for RSA it would show up in cold-start.
- Key generation takes microseconds, not seconds. Plugin author runs `carbon plugin keygen` once, gets a keypair, ready.
- ed25519 has no known weaknesses against classical attackers. Quantum is a longer story — see "post-quantum" below — but for the v1.0 horizon, ed25519 is the default everyone in the cryptography literature recommends.
- It's what `minisign`, `signify`, `age`, `ssh-keygen -t ed25519`, and most modern signing tools default to. Plugin authors who use any of those workflows will recognise the shape immediately.

We could pick X25519/Ed448 for theoretical post-quantum resilience hedge; we don't, because the wider tooling ecosystem is ed25519-shaped and matching that ecosystem is more valuable than a hypothetical PQ hedge that won't matter for years.

We could pick Sigstore (the cosign + Fulcio + Rekor stack). Sigstore has real benefits — keyless signing via OIDC, transparency log, certificate-revocation built in. The cost is operational: Sigstore is a service the user's machine has to talk to at signature-verify time, the transparency log is an additional dependency, and the OIDC flow assumes a publisher's identity is bound to a hosted identity provider (GitHub, Google, etc.). For an ecosystem at our scale, this is a lot of moving parts to take a dependency on. We document Sigstore as a v3+ option if Carbon's ecosystem ever needs npm-style transparency-log defences; v1.0 stays on plain ed25519.

We could pick X.509 + a certificate authority. We deliberately don't. X.509's complexity is the source of an entire industry of vulnerabilities; the simpler "publisher key is the thing the user trusts directly" model is easier to reason about and matches what `minisign`, the Rust ecosystem (`cargo`'s emerging signing story), and the Wasm component model are doing.

## The `.carbon_sig` section: embedded vs sidecar

There's a design choice between two ways to attach the signature to the plugin's bytes:

- **Sidecar `.tar.sig`:** a separate file alongside the `.tar`. Distribution requires both files to travel together; the `carbon plugin add <url>` resolver knows to fetch both. Simple, transparent, easy to inspect with `cat foo.tar.sig`.
- **Embedded `.carbon_sig` section:** a custom section in the plugin DLL/dylib/SO (or in the tar's metadata) containing the signature. The signature travels inside the file it signs. Same model as Authenticode (Windows Code Signing) and macOS code signatures — the signature is part of the executable.

The brief specifies an embedded `.carbon_sig` section as the v1.0 mechanism. The reasoning:

- One file to distribute. Plugin authors who upload a `.tar` to GitHub Releases don't have to remember to also upload a `.sig`; the signature is *in* the tar.
- The signature is harder to lose. A naive copy of "just the binary" still includes the section.
- Tooling can verify a plugin file in isolation: `carbon plugin verify foo.tar` just reads the file, finds the `.carbon_sig` section, parses out the signature and the publisher fingerprint, looks up the key, and checks the signature against the rest of the file.
- The section is self-bootstrapping: it contains a fingerprint of the publisher key, the signature itself, the algorithm identifier (`ed25519`), and a small magic prefix so the section is unambiguous.

The implementation is straightforward: the `carbon plugin publish` CLI command builds the unsigned tar, computes the sha256 of "the tar minus the `.carbon_sig` section's reserved bytes," signs that hash, and writes the signature into the reserved bytes. The verifier knows to skip the signature section's own bytes when computing the hash. This is the standard way embedded signatures work; details lifted from Authenticode and `cosign`'s container-image signing.

For per-platform DLLs *within* the tar — `.so`, `.dylib`, `.dll` — we don't sign each one separately. The whole tar is the signed unit. If someone wants per-binary signatures (e.g. macOS Hardened Runtime requires the dylib itself to be signed), that's a separate signing step layered on top: each plugin DLL is also code-signed with the publisher's Apple Developer ID (for macOS) or Authenticode certificate (for Windows). But the *Carbon-level* signature is over the tar.

## The publisher key in `carbon.toml [publishers]`

The trust root for a Carbon app is its `carbon.toml`'s `[publishers]` table. This is where the user (or app developer) declares "I trust these public keys to sign plugins." The shape, lifted from `carbon-ideas/production/runtime-v1/04-plugin-distribution.md`:

```toml
[publishers]
"carbon-org" = { keyUrl = "https://carbon.dev/.well-known/carbon-publishers.txt" }
"acme.example" = { key = "RWS_inline_public_key_here" }
"local-team" = { keyFile = "./team-keys/release.pub" }
```

Three forms, in priority order of reasonable use:

- **Inline `key`:** the public key is in `carbon.toml` directly. Convenient for one-off trust of a specific publisher; the key is right there in version control where every reviewer sees it. Recommended default for small teams and trusted vendors.
- **`keyFile`:** path to a file containing the key. Useful when a team has a release-team-shared keyfile checked into the repo (or referenced from a sibling directory). Same trust model as inline; just a file-system indirection.
- **`keyUrl`:** fetch the key from a URL. The fetch happens at install time; the key is then cached in the lockfile. Useful for publishers who rotate keys and want to update them by serving a new file. The risk: the URL becomes a centralisation point — if attacker can MITM that URL on the day a user runs `carbon plugin add` for the first time, they substitute their own key. Mitigation: require HTTPS, and the lockfile pins the key hash so subsequent installs verify against the recorded key, not against whatever the URL serves.

The lockfile (`carbon-plugins.lock`) records the exact public key bytes that were used to verify each plugin install. On subsequent loads, the host verifies the plugin's signature against the lockfile's recorded key — not against `carbon.toml`'s reference. This means changing `carbon.toml [publishers]` after install doesn't silently change which plugins verify; the user has to explicitly run `carbon plugin sync` or `carbon plugin reinstall` to pick up new keys, and the diff in the lockfile makes the change reviewable.

The system trust store at `~/.carbon/publishers/` is a fallback for publishers the user has trusted across multiple apps. When `carbon.toml` doesn't list a publisher, the host falls back to the system store. The store is populated explicitly via `carbon plugin trust add <publisher> --key <file>`; there is no automatic addition. We do not ship a built-in list of "well-known publishers" trusted by default — every Carbon app starts with zero trusted publishers, and the user (or the app's `carbon.toml`) explicitly declares each one. This is the "no global namespace squatting; no implicit trust" stance.

## The anti-rollback counter

Signing alone doesn't defend against version downgrade attacks. An attacker who can get an older signed version of a plugin in front of the user (via a compromised mirror, a stale CDN cache, a downgrade in a man-in-the-middle position) can re-introduce a vulnerability that's been fixed. The signature is still valid — the older version was legitimately signed at the time. The defence is the **anti-rollback counter**.

Each plugin manifest declares a monotonically increasing counter:

```toml
# plugin.toml of carbon-clipboard 1.2.4
[runtime]
abi_version = 1
rollback_counter = 47
```

The counter increments every release. It does not have to match semver — a security release that fixes a CVE in `1.2.3` and re-issues as `1.2.4` bumps the counter even though the version number's increment is small.

The host stores, per plugin, the highest counter value it has ever seen for that plugin. Storage location:

- **macOS:** the user's keychain (`Security.framework`'s generic password store), keyed by `(app_id, plugin_name)`. Survives app reinstalls; backed up via Time Machine; user-visible in Keychain Access.
- **Windows:** the user's Credential Manager (Windows Vault), keyed similarly. Roams with the user's profile.
- **Linux:** the user's `secret-service` (libsecret/gnome-keyring/KWallet) on systems that have it, with a fallback to a file under `${XDG_DATA_HOME}/carbon/` for systems that don't.

When the host loads a plugin, it reads the stored counter and compares to the manifest's counter:

- If stored < manifest: the manifest is newer or first-time. Update stored to manifest's value. Proceed.
- If stored == manifest: same version we've seen. Proceed.
- If stored > manifest: rollback attempt. Refuse to load with a clear error: "carbon-clipboard rolled back from counter 47 to 32; refusing to load. Use `carbon plugin reset --reauthorize` if this is intentional."

The reset is intentionally awkward. A legitimate downgrade is rare (the user actually wants to install an older version; a regression in 1.2.4 forces them back to 1.2.3). When it happens, the user explicitly clears the stored counter, accepting that they're disabling rollback protection for this plugin one time.

The counter is per-plugin, not per-publisher, because publishers ship multiple plugins and a rollback of one shouldn't unlock rollbacks of the others. The counter is per-app, because two apps that load the same plugin have independent trust histories — uninstalling one app shouldn't reset the other's anti-rollback state.

The OS-keychain choice instead of a filesystem file: the keychain is the right place for "small secret tied to user identity," and the rollback counter is exactly that. A filesystem file in the app's data directory is reset on app reinstall, which would silently re-enable rollback. Keychain entries persist.

## At-install vs at-load: what gets checked when

The defence layers run at two points: install and load. The split matters because they catch different attack windows.

**At install time** (`carbon plugin add <url>`):
1. Fetch the bundle.
2. Verify sha256 against the URL's recorded value (defends against transit corruption; comes from the user's `carbon.toml` reference).
3. Verify signature against `carbon.toml [publishers]` or system trust store (defends against unauthorised publisher).
4. Verify ABI version against the host (defends against incompatible plugin from same publisher).
5. Read manifest counter; compare to stored anti-rollback counter (defends against downgrade).
6. Write lockfile entry capturing all of the above.
7. Update stored anti-rollback counter.

**At load time** (every host startup):
1. Read lockfile entry.
2. Compute sha256 of the on-disk plugin tar (or extracted DLL); compare to lockfile (defends against post-install tampering).
3. Verify signature against lockfile-recorded publisher key (defends against tampering of the publisher-key reference itself).
4. Verify anti-rollback counter (defends against post-install rollback).
5. ABI handshake (`versioning-policy.md`) — does the plugin's expected host ABI match what we offer? (Defends against host downgrade with old plugin.)
6. Symbol-surface walk (`loader-hardening.md`).
7. `LoadLibraryExW` / `dlopen`.
8. Call `carbon_plugin_entry`.

Every check is cheap. The cumulative cost on every host startup, for a typical app with five plugins, is under 1 ms total — invisible compared to the ~100 ms cold-start budget.

If any check fails at load time, the host emits a structured error and continues without that plugin. The app still starts; the missing plugin is reported in the inspector and on the terminal; the user can run `carbon plugin verify` for a manual audit. This is friendlier than refusing to start the app altogether — the rest of the app still works, the user can decide what to do.

## Cross-references to adjacent strategy

This file is one piece of a longer code-signing story. Two adjacent files handle related concerns:

- **`04-security-and-capabilities/code-signing-strategy.md`:** the broader strategy for what gets signed in the Carbon ecosystem — the host binary itself, the app bundle, plugins, updater payloads. Plugin signing as described in this file is one strand of that; the cross-file consistency (do we use the same key infrastructure for app and plugin signing? do we share the trust store?) is decided there.
- **`09-distribution-and-updater/code-signing-cloud-hsm.md`:** where the publisher key actually lives. For solo plugin authors, ed25519 keys on a laptop with a YubiKey for the highest-stakes operations is enough. For organisations publishing plugins from CI, a cloud HSM (AWS KMS, GCP Cloud KMS, Azure Key Vault) is the right answer — the signing happens in CI, the private key never leaves the HSM, multiple maintainers can sign without sharing key material. That's a `09` concern, not this file's, but the plugin-signing format described here works the same against either backend (the HSM produces an ed25519 signature; the verifier doesn't care where it was produced).

The TPM/secure-enclave-on-developer-laptop story for plugin authors is an open question. macOS's Secure Enclave can hold ed25519 keys; Windows' TPM can; YubiKeys can. Whether `carbon plugin keygen` defaults to "key on disk" or "key in hardware" is a UX question for the CLI epic; the cryptographic flows are identical either way.

## Revocation: what we don't ship at v1.0

A revocation set — a list of (publisher, plugin, version) tuples that should refuse to load even if their signatures are valid — defends against the case where a publisher's key has been stolen and the attacker is shipping signed-but-malicious updates. The refusal has to come from somewhere outside the publisher's own infrastructure, because the publisher's own infrastructure is what got compromised.

At v1.0, we don't ship revocation. Reasoning:

- The set has to be served from somewhere, signed by something — which puts us in the position of being a trust root for the entire ecosystem. That's a real operational commitment we don't have the bandwidth for.
- The actual blast radius without revocation is bounded: the user has explicitly trusted each publisher in their `carbon.toml`; if a publisher is compromised, the user removes their key from `[publishers]` and their next `carbon plugin sync` refuses to load anything signed by that key. This is manual but it works.
- Adding revocation later is straightforward: a `carbon-revocations.toml` published by a future revocation authority, fetched and verified at install time, consulted at load. The format is compatible with what we'd add in v2 if needed.

What we *do* ship at v1.0 is the prerequisite for revocation: the lockfile records exactly which publisher key signed each plugin, so a future revocation set can target specific (publisher_key, plugin, version) tuples. The ground truth is in place; the revocation infrastructure layers on later.

The `carbon-ideas/features/security/07-plugin-abi-security.md` source mentions periodic refresh of a revocation set from a "TUF mirror"; that's the v2+ shape if we ever ship it. TUF is the right protocol for this — explicitly designed for software-update revocation — but it's also significant scope. Defer.

## What this costs operationally

Plugin authors:

- One ed25519 keypair per publisher identity. `carbon plugin keygen` generates it. Public key goes in their docs / `well-known` URL. Private key stays on a YubiKey or in a cloud HSM.
- `carbon plugin publish` signs the tar and uploads. About 100 ms of additional time per publish for the signing step.
- Key rotation policy: rotate every N years, or on suspected compromise. Documented in the plugin author's guide; not enforced by tooling.

App developers:

- Add `[publishers]` entries for each publisher whose plugins they use. Once per publisher per app, not once per plugin.
- Review the lockfile when it changes. The lockfile diff is the audit point — a new permission, a new publisher, a new plugin all show up.

Carbon-native team:

- Document the signing flow.
- Ship the `carbon plugin keygen`, `carbon plugin publish`, `carbon plugin verify` CLI commands.
- Maintain the `minisign`-compatible signature format definition as part of the stable ABI.
- Operate no infrastructure. The trust roots are declared per-app; we don't run a registry; we don't run a key server; we don't run a revocation authority. If someone in the ecosystem wants to start a "Carbon publishers directory" service later, that's a community project, not a carbon-native commitment.

End users:

- See clear errors when a plugin's signature is bad. Decide whether to trust new publishers when prompted.
- The default-deny stance means the failure modes are loud (the plugin doesn't load and the user knows why), not silent.

This is the simplest defensible v1.0 signing story. It's not the absolute strongest possible defence; it doesn't ship transparency logs, doesn't have global revocation, doesn't bind publisher identities to legal-name-shaped certificates. It does have enough structure that "the bytes on the user's machine match what the publisher published, and the user explicitly trusted the publisher" is unambiguous — which is the property that actually matters for v1.

## Open sub-questions

1. **What's the exact serialisation format for `.carbon_sig`?** Probably a TLV layout: type (algorithm identifier), length, value (signature + public-key fingerprint). Borrow `minisign`'s on-disk format for compatibility with existing tooling? Decide and freeze.
2. **How does `carbon plugin keygen` integrate with hardware tokens?** YubiKey via PIV? macOS Secure Enclave via the Keychain? The CLI epic's `language-choice.md` decision affects this — Rust has the cleanest ecosystem (`yubikey` crate, `security-framework` crate); TS-on-Bun would be more painful. Decide downstream of language choice.
3. **What's the format of the `~/.carbon/publishers/` system store?** A directory of `<fingerprint>.pub` files? A single `publishers.toml`? Either works; pick the simpler one (probably the directory).
4. **How should the rollback counter behave when the user uninstalls and reinstalls the same app?** Currently the keychain entry persists, which is correct for security but might confuse a user reinstalling after a clean wipe. Probably fine; `carbon plugin reset --reauthorize` exists for the legitimate-need case.
5. **Do we ship a lightweight transparency log later, or commit to "trust roots are per-app, end of story"?** A community-run log of "plugin X version Y was signed by publisher Z at time T" gives ecosystem-wide audit without the operational complexity of a full TUF deployment. Worth filing as a v2 idea if Carbon's plugin ecosystem grows past a few dozen publishers.
