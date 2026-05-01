# Publish & Updater

`carbon publish` is the user-facing seam between a built artifact and the world. Two flavours: `publish app` and `publish plugin`. Both share an Ed25519 signing infrastructure (`carbon signer`) and a content-addressed manifest format.

## Signing — the shared backbone

Every release artifact is signed with an Ed25519 key. Same key infrastructure for app updates and plugin distribution.

### Key generation

```
carbon signer generate --out keys/ --password-env CARBON_KEY_PASSWORD
```

Produces `keys/private.key` (encrypted with argon2id-derived key from the env var) and `keys/public.key`. Format is minisign-compatible so existing tooling (`minisign(1)`) Just Works for verification by third parties.

### Signing

```
carbon signer sign dist/x86_64-pc-windows-msvc/myapp-1.2.0.msi \
  --key keys/private.key \
  --password-env CARBON_KEY_PASSWORD \
  --out dist/x86_64-pc-windows-msvc/myapp-1.2.0.msi.sig
```

Implementation: `ed25519-dalek` for the signature, file format:

```
untrusted comment: signature from carbon
RWQf6LRCGA9...base64...
trusted comment: timestamp:1730812345 file:myapp-1.2.0.msi
==base64-of-ed25519-signature-of-trusted-comment==
```

### Verification

`carbon signer verify <file> --signature <file>.sig --public-key <key>` — exits 0 on valid, non-zero on mismatch. Used by the updater client and by `carbon plugin add`.

## Code signing per OS (orthogonal to updater signing)

Updater signing (above) protects the binary in flight. OS-level code signing protects it at install time — without it, OS warns/blocks.

### Windows — Authenticode

Built-in path uses `signtool` (Windows SDK). Cross-platform path uses `osslsigncode` (works on macOS/Linux build agents):

```
# native
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 ^
  /f cert.pfx /p $env:CARBON_PFX_PASSWORD ^
  dist\x86_64-pc-windows-msvc\msi\myapp-1.2.0.msi

# cross-platform
osslsigncode sign -h sha256 -t http://timestamp.digicert.com \
  -pkcs12 cert.pfx -pass "$CARBON_PFX_PASSWORD" \
  -in myapp-1.2.0.msi -out myapp-1.2.0.signed.msi
```

For cloud-HSM signing (Azure Key Vault, AWS CloudHSM, DigiCert KeyLocker), `signCommand` config in `carbon.config.ts`:

```ts
export default {
  signing: {
    windows: { command: "azuresigntool sign -kvu {{cert.url}} ... {{file}}" }
  }
}
```

### macOS — codesign + notarytool

```
codesign --force --deep --options runtime --timestamp \
  --sign "Developer ID Application: Acme Corp (TEAMID)" \
  --entitlements src-carbon/entitlements.plist \
  dist/aarch64-apple-darwin/app/MyApp.app

xcrun notarytool submit dist/aarch64-apple-darwin/dmg/MyApp-1.2.0.dmg \
  --apple-id "$APPLE_ID" --team-id "$TEAM_ID" \
  --password "$NOTARYTOOL_APP_PASSWORD" --wait

xcrun stapler staple dist/aarch64-apple-darwin/dmg/MyApp-1.2.0.dmg
```

`carbon publish app` orchestrates these steps end-to-end when a `.p12` cert and notarytool credentials are configured.

### Linux

No mandatory signing; convention is detached GPG signature alongside the artifact for distros that care:

```
gpg --detach-sign --armor dist/x86_64-unknown-linux-gnu/deb/myapp_1.2.0_amd64.deb
```

For AppImage, `zsync` files alongside the AppImage enable delta updates:

```
zsyncmake dist/x86_64-unknown-linux-gnu/appimage/MyApp-1.2.0.AppImage
```

## `latest.json` — updater manifest

The runtime updater polls a URL configured at build time (`carbon.config.ts` → `updater.endpoints`). The response is a JSON manifest. Schema:

```json
{
  "version": "1.2.3",
  "pub_date": "2026-04-29T10:30:00Z",
  "notes": "Bug fixes and performance improvements.",
  "channel": "stable",
  "min_version": "1.0.0",
  "platforms": {
    "windows-x86_64": {
      "signature": "RWQf6LR...base64...",
      "url": "https://updates.example.com/myapp/1.2.3/myapp-1.2.3-x86_64.zip"
    },
    "darwin-aarch64": {
      "signature": "RWQf6LR...",
      "url": "https://updates.example.com/myapp/1.2.3/myapp-1.2.3-aarch64.app.tar.gz"
    },
    "darwin-x86_64": { "signature": "...", "url": "..." },
    "linux-x86_64": { "signature": "...", "url": "..." }
  }
}
```

Notes:
- `signature` is the ed25519 signature *of the archive*, base64-encoded, minisign-format.
- `min_version` lets a release require an intermediate hop (e.g., 0.x must update to 1.0 before 1.2.3).
- The archive itself is the "updater bundle" produced by `carbon build --bundle updater` — a `tar.gz` (Unix) or `zip` (Windows) of the executable + assets, *not* an installer. The updater swaps files in place; installers run only on first install.

## Channels & staged rollouts

```
carbon publish app --channel beta
carbon publish app --channel stable --rollout 10
```

`--channel` writes to `latest-{channel}.json`. The runtime polls the channel configured in the app (default `stable`); users opt into beta/nightly via app settings.

`--rollout N` percentage-gates the rollout: the manifest's `rollout` field plus a stable hash of `installation-id` decides whether a given installation sees the new version. Same approach as Sparkle's phased rollouts.

## Backends

`carbon publish` writes to a configurable backend. v1 supports:

- **S3-compatible** (AWS S3, Cloudflare R2, Backblaze B2): `--backend s3 --bucket <b> --prefix <p> --endpoint <url>`. Credentials via env (`AWS_ACCESS_KEY_ID`, etc.) or named profile.
- **GCS**: same shape.
- **Filesystem** (for self-hosted): `--backend fs --path /var/www/updates`.

Implementation wraps `aws-sdk-s3` (Rust) for S3-likes, `google-cloud-storage` for GCS. Each upload is content-addressed (`<bucket>/<prefix>/<version>/<file>`) and atomic (upload to `<file>.tmp`, then `rename`).

## In-app updater — Rust API sketch

The updater is a Rust crate, `carbon-updater`, automatically wired in if `updater.endpoints` is configured at build.

```rust
pub struct Updater {
    endpoint: Url,
    public_key: PublicKey,
    current_version: Version,
    install_dir: PathBuf,
    channel: String,
}

impl Updater {
    pub async fn check(&self) -> Result<Option<UpdateInfo>> {
        let url = self.endpoint.join(&format!("latest-{}.json", self.channel))?;
        let manifest: Manifest = reqwest::get(url).await?.json().await?;
        if manifest.version <= self.current_version {
            return Ok(None);
        }
        if manifest.min_version > self.current_version {
            return Err(Error::IntermediateRequired(manifest.min_version));
        }
        let target = current_target();
        let plat = manifest.platforms.get(target).ok_or(Error::NoPlatform)?;
        Ok(Some(UpdateInfo {
            version: manifest.version,
            url: plat.url.clone(),
            signature: plat.signature.clone(),
            notes: manifest.notes,
        }))
    }

    pub async fn download_and_stage(&self, info: &UpdateInfo) -> Result<StagedUpdate> {
        let bytes = reqwest::get(&info.url).await?.bytes().await?;
        verify_signature(&self.public_key, &bytes, &info.signature)?;
        let staging = self.install_dir.join("updates").join(info.version.to_string());
        extract_archive(&bytes, &staging)?;
        Ok(StagedUpdate { staging, version: info.version.clone() })
    }
}
```

The actual swap-and-restart is OS-specific (Windows: locked exe → write `.new`, scheduled rename on next boot via `MoveFileEx` flag; macOS: `app` bundle replacement via `NSFileCoordinator`; Linux: `execve` self with new binary). All three live in `carbon-updater/src/install/<os>.rs`.

JS-side API:

```ts
import { update } from "carbon:updater";

const info = await update.check();
if (info) {
  await update.download(info, { onProgress: (p) => /* ... */ });
  if (await prompt.confirm(`Restart to apply ${info.version}?`)) {
    await update.applyAndRestart();
  }
}
```

## `carbon publish app` flow

1. Verify all required signed bundles for the requested platforms exist under `dist/`.
2. Read git/file metadata for `version`, `notes` (from `CHANGELOG.md` or `--notes` flag).
3. For each platform: ed25519-sign the updater archive (not the installer), produce `<file>.sig`.
4. Construct `latest-<channel>.json` from artifact paths + signatures.
5. Upload artifacts and manifest to the configured backend, atomic-rename last.
6. Print final URLs and a verification command (`minisign -V -P <pub> -m <archive> -x <sig>`).

A `--dry-run` flag does steps 1–4 in a tmp dir, prints the would-be uploads, and exits.
