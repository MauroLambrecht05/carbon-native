# `carbon signer` and `carbon publish`

These two verbs handle release-time concerns: how artifacts get signed, and how signed artifacts get pushed to where users will receive them. They're the bridge between "the build works" and "users can install it." Both are non-negotiable for v1.0; without them, carbon-native cannot ship.

This file describes what each verb does at the CLI level. The deeper details of *what* gets signed (signature formats, key management, cloud HSM integration), *what* gets published (installer formats, channels), and how the updater protocol consumes the published manifest — those live in `09-distribution-and-updater/` and `04-security-and-capabilities/code-signing-strategy.md`. The CLI epic owns the verbs; the distribution epic owns the formats.

## `carbon signer`

`carbon signer` manages ed25519 keypairs used for signing carbon-native release artifacts and updater manifests. It has three subcommands:

- **`carbon signer generate`** — produce a new keypair. Private key encrypted with a passphrase (read from `CARBON_SIGNER_PASSWORD` env var, never an interactive prompt — CI compatibility). Public key written alongside, in a minisign-compatible format. Stored under `~/.carbon/keys/<name>.pub` and `<name>.key` by default; `--out <path>` overrides.
- **`carbon signer sign <file>`** — sign a file with a known keypair. Output: a `.sig` file beside the input. Supports `--key <path>` to pick a non-default key.
- **`carbon signer verify <file>`** — verify a signature. Reads `.sig` next to the file unless `--sig <path>` is passed. Exits zero on valid, non-zero on invalid.

These three verbs are minisign-compatible by design. Anyone who has `minisign(1)` installed can verify a carbon-native signature using a generic tool, and vice versa. We don't invent a new format. Cite: `09-distribution-and-updater/code-signing-cloud-hsm.md` for the exact format details.

`carbon signer rotate` is in the v1.0 surface as well, but it's a more complex operation:

- Cross-signs a new keypair with the existing one.
- Updates the updater manifest's `keyring` field to include both the old and new public keys, with validity windows.
- Marks the old keypair for retirement (the manifest stops using it after the validity window).
- Rotation does not invalidate already-signed artifacts; existing signatures keep working.

This is what `09-distribution-and-updater/channels-and-rollouts.md` and `09-distribution-and-updater/code-signing-cloud-hsm.md` describe. The CLI verb is the entry point.

`carbon signer list-keys` prints the keys carbon knows about (public components only, never private). Useful for "which key did I sign this with?"

### Key storage

Default location is `~/.carbon/keys/`. Permissions on Unix are 0700 on the directory, 0600 on the private key. On Windows, ACLs restrict to current user only.

The encrypted private key uses the same format as minisign (Ed25519 + Argon2id-derived key + xchacha20-poly1305). We do not re-invent KDF parameters; we use minisign's defaults so cross-tool verification is possible.

For cloud HSMs (Azure Key Vault, DigiCert KeyLocker, SignPath, AWS KMS), the private key never lives in `~/.carbon/keys/`. Instead, the user configures `signCommand` in `carbon.toml`:

```toml
[signer]
type = "command"
sign_command = "azuresigntool sign --kvu https://... --tr http://timestamp.digicert.com $FILE"
verify_command = "openssl dgst -sha256 -verify $PUBKEY -signature $SIG $FILE"
public_key_path = "./signing-pub.key"
```

When `sign_command` is set, `carbon signer sign` shells out to it instead of using the local key. This pattern is how Tauri 2 handles cloud HSMs and we adopt the same shape for compatibility.

### Plugin signing

Plugin signing uses the same `carbon signer` verbs but with `--purpose plugin` (vs the default `--purpose app`). The signed artifact is the plugin's signed-tar bundle (per `03-plugin-system/distribution-format.md`). Different purposes prevent cross-use (a key signed for app updates can't also sign plugins, and vice versa).

This is set up so that plugin authors can have their own publisher keys without the framework having a centralised key registry. The publisher's pubkey lives in the plugin marketplace index (or in `carbon.toml [publishers]` for direct-install plugins).

## `carbon publish`

`carbon publish` is more complex because it has multiple subcommands for what's being published.

### `carbon publish app`

The most common case. Pushes a built+bundled+signed app artifact to a release destination, generates the updater manifest, and updates the channel index.

What it does, end to end:

1. Take the input (`--input dist/`, default `./dist/`).
2. Verify the build is signed (call `signer verify` internally).
3. Generate the updater manifest. Format is the JSON from `09-distribution-and-updater/updater-protocol.md` — version, changelog, per-platform-architecture artifact URLs, signatures, sha256s.
4. Upload artifacts to the configured destination (S3, R2, GCS, GitHub Releases, or local filesystem).
5. Update the channel manifest at the well-known URL (`latest-stable.json`, `latest-beta.json`, etc.).
6. Optionally set the rollout percentage (`--rollout 10` means "this version is live for 10% of users; the rest stay on the previous version until ready").
7. Print the published URLs and the next-step instructions.

The destination is configured in `carbon.toml`:

```toml
[publish.destination]
type = "s3"
bucket = "carbon-releases"
prefix = "my-app/"
region = "us-east-1"
# AWS creds via env or ~/.aws/credentials
```

Other destinations: `r2` (Cloudflare R2 — same as S3 with a different endpoint), `gcs` (Google Cloud Storage), `github-releases` (the GitHub Releases API for a configured repo), `filesystem` (write to a directory; useful for self-hosted release infrastructure).

The "filesystem" destination is the escape hatch for any setup we didn't anticipate — write to a directory, you handle the rest.

### `carbon publish plugin`

Same shape but for plugins. Pushes the plugin's signed-tar bundle to a destination (default: the configured plugin-publisher S3, or the plugin's GitHub Releases). Updates the plugin's index file (the static-file index from `03-plugin-system/marketplace-shape.md`).

### `carbon publish status`

Prints the current state of the published channels: what version is live, what rollout percentage, what the most recent artifact's hash is. Useful when you're deciding whether to push a new version.

### `carbon publish rollback`

Reverts the channel manifest to point at the previous version. Useful when a release went bad.

This is a *channel-level* rollback (the manifest now advertises the older version as latest); it doesn't touch already-installed user copies. For per-user rollback, the updater client handles that automatically via the A/B partition + crash-counted auto-rollback (`09-distribution-and-updater/ab-rollback.md`).

### `carbon publish yank <version>`

Marks a version as withdrawn. The updater stop-list endpoint (per `09-distribution-and-updater/`) tells running clients to refuse to start that version. For active malware or critical bugs.

Stronger than `rollback` — `rollback` says "advertise the older version as latest"; `yank` says "actively prevent users from running this one."

## How signer and publish interact

The flow:

```
carbon build           → produces unsigned binary in ./dist/
carbon bundle          → wraps into installer formats (NSIS, .app, .deb, AppImage)
carbon signer sign     → signs each installer (or the binary directly, depending on OS)
carbon publish app     → uploads + manifest + channel update
```

`carbon publish` will refuse to upload an unsigned artifact, with a clear error pointing at `carbon signer sign`. This is enforced at the publish step, not at build, because building unsigned artifacts is fine for local testing.

## What gets signed at what level

Three different things might get signed, sometimes redundantly. Worth being clear about which:

1. **Internal carbon-mini signature** — a `.carbon_sig` section in the binary, signed by carbon's own ed25519 key. The runtime verifies this on every boot (and during plugin loading). This is for tamper detection independent of the OS code-signing infrastructure.
2. **OS code signature** — Microsoft Authenticode on Windows, Apple codesign on macOS, GPG-detached on Linux. This is what the OS verifies at install time / first launch.
3. **Updater manifest signature** — ed25519 over the JSON manifest, verified by the running carbon-mini before downloading an update.

`carbon signer sign` covers (1). `carbon bundle` (with the appropriate signing config) handles (2). `carbon publish app` generates and signs (3).

The user-visible flow is: `carbon publish app` orchestrates all three, given that the keys and configs are set up.

## Cloud HSM support

For real production releases, the private signing key should never live on a developer's laptop. Cloud HSMs solve this:

- **Azure Key Vault**: integrate via `azuresigntool` (Microsoft's tool). Configure `signCommand` to invoke it.
- **DigiCert KeyLocker**: integrate via `KeyLockerSigningTool`. Same shape.
- **SignPath**: integrate via their CLI. Same shape.
- **AWS KMS**: doesn't have native code-signing; would need a custom adapter.

The CLI's job is to call out to whichever tool is configured. We do not implement HSM protocols ourselves. We just compose the user's existing tools.

## Errors and recovery

`carbon publish` is the verb where the most can go wrong. Specific error categories:

- **Network failure mid-upload**: retry with exponential backoff. After 3 retries, fail with the last error and a "the upload was incomplete; run `carbon publish status` to see what's there" message.
- **Auth failure**: clear error pointing at the destination's documentation. Don't try to refresh tokens silently.
- **Signature verification failure**: refuse to upload, point at `carbon signer verify`.
- **Notarization failure (macOS)**: this happens *during* publish for macOS artifacts. The flow is: upload artifact → submit to Apple notary → poll for result → staple the ticket to the local artifact → re-upload the stapled version. Each step can fail. We surface each failure with Apple's own error codes attached.
- **Channel manifest update conflict**: if another publish ran concurrently and updated the manifest first, fail with "manifest moved during publish; pull latest and retry" (CAS-style concurrent writes detection).

Errors use the structured-error system from `error-ux.md`. Each error has a `Cnnnn` code and a remediation link.

## What's not in the v1.0 publish surface

- **`carbon publish docs`** — for pushing the docs site. The docs site is its own deployment, lives outside this CLI.
- **`carbon publish telemetry`** — there is no telemetry. There is nothing to publish.
- **`carbon publish marketplace`** — for pushing to a hypothetical SaaS plugin marketplace. We're not shipping a SaaS marketplace; if/when the static-file registry index lands, `carbon publish plugin` to a configured destination is the publish flow.

## Open sub-questions

1. **Does `publish app` automatically run `bundle` first if the inputs aren't ready?** Tauri does this implicitly. I'd argue against — explicit pipelines are easier to debug. `publish` requires `bundle` was run; clear error otherwise. (But this is not a strong opinion.)
2. **How does `publish status` authenticate?** It needs to read the channel manifest, which might require the destination's read credentials. For S3 with public-read buckets, no creds needed; for private buckets, full creds. Worth being explicit in the docs.
3. **Should there be a `publish dry-run`?** Probably yes — print what would be uploaded, where, with what signatures. Doesn't hit the network. Useful for CI smoke tests. Low cost to add.
4. **Where does the rollout-percentage state live?** In the channel manifest itself (so all clients see the same value) or in a side-channel (so the manifest is purely declarative and rollout is policy)? The default I'd suggest is: in the manifest, since that's the simplest correct shape and matches how Tauri's updater works.
