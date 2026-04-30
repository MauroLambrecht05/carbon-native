# Updater (`@tauri-apps/plugin-updater`)

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical references:
- https://v2.tauri.app/plugin/updater/
- https://v2.tauri.app/distribute/sign/

In Tauri 2.x the updater is a separate plugin (`tauri-plugin-updater`) rather than a built-in module. Add it via `tauri add updater`.

## Keys (ed25519)

Generate once:

```bash
tauri signer generate -w ~/.tauri/carbon
# → carbon.key (private) + carbon.key.pub (public)
```

- The **public key** goes into `tauri.conf.json` under `plugins.updater.pubkey` (base64).
- The **private key** stays on the build/CI host as `TAURI_SIGNING_PRIVATE_KEY` (with optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`).

Signatures are produced automatically during `tauri build` when both env vars are present and `bundle.createUpdaterArtifacts` is truthy.

## Endpoint Configuration

```json
"plugins": {
  "updater": {
    "endpoints": [
      "https://releases.example.com/{{target}}/{{arch}}/{{current_version}}",
      "https://fallback.example.com/{{target}}/{{arch}}/{{current_version}}"
    ],
    "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIH...",
    "windows": { "installMode": "passive" },
    "dangerousInsecureTransportProtocol": false
  }
}
```

Placeholders expanded at runtime:
- `{{target}}` — `windows`, `linux`, `darwin`
- `{{arch}}` — `x86_64`, `aarch64`, `i686`, `armv7`
- `{{current_version}}` — the running app's semver

`installMode` (Windows): `passive` (progress bar, no prompts), `basicUi` (minimal UI), `quiet` (silent).

## Manifest Format

The endpoint must return JSON with this shape:

```json
{
  "version": "1.3.0",
  "notes": "Bug fixes and performance improvements.",
  "pub_date": "2026-04-29T10:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "dW50cnVzdGVkIGNvbW1lbnQ6...",
      "url": "https://releases.example.com/Carbon_1.3.0_x64-setup.nsis.zip"
    },
    "darwin-aarch64": {
      "signature": "dW50cnVzdGVkIGNvbW1lbnQ6...",
      "url": "https://releases.example.com/Carbon_1.3.0_aarch64.app.tar.gz"
    },
    "darwin-x86_64": {
      "signature": "...",
      "url": "https://releases.example.com/Carbon_1.3.0_x86_64.app.tar.gz"
    },
    "linux-x86_64": {
      "signature": "...",
      "url": "https://releases.example.com/carbon_1.3.0_amd64.AppImage.tar.gz"
    }
  }
}
```

The `signature` field is the **content of the `.sig` file** produced during build (base64-encoded minisign-style signature over the archive).

A `404` (or HTTP 204) response means "no update available".

## Channels

Tauri does not have a built-in channel concept beyond what you encode in the endpoint URL. Common pattern: `https://releases.example.com/{channel}/{{target}}/{{arch}}/{{current_version}}` where the client provides `channel` via `Updater::builder().header(...)` or by selecting a different endpoint at runtime.

## In-App API (`@tauri-apps/plugin-updater`)

```ts
import { check } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';

const update = await check();
if (update?.available) {
  console.log(`Update ${update.version} from ${update.date}: ${update.body}`);
  await update.downloadAndInstall((event) => {
    switch (event.event) {
      case 'Started':      console.log('size', event.data.contentLength); break;
      case 'Progress':     console.log('chunk', event.data.chunkLength);  break;
      case 'Finished':     console.log('done'); break;
    }
  });
  await relaunch();
}
```

Granular control:

```ts
await update.download((e) => {/* progress */});
await update.install();
```

Headers / proxy / timeout via `check({ headers: {...}, timeout: 30_000, proxy: '...' })`.

## Rust API

```rust
use tauri_plugin_updater::UpdaterExt;

let handle = app.handle().clone();
tauri::async_runtime::spawn(async move {
    if let Some(update) = handle.updater().unwrap().check().await? {
        update.download_and_install(
            |chunk_len, content_len| { /* progress */ },
            ||                       { /* download finished */ },
        ).await?;
        handle.restart();
    }
});
```

## Behavioural Differences per OS

- **Windows (NSIS/MSI)** — downloads the `.zip`, extracts, and runs the embedded installer. The current process must exit; the installer launches the new version. Requires admin if `installMode: perMachine`.
- **macOS** — extracts `.app.tar.gz`, replaces `Carbon.app` in place, and `relaunch()` re-launches. Works without admin if the user owns `/Applications/Carbon.app`.
- **Linux AppImage** — replaces the running AppImage file (the kernel keeps the open file mapped until exit). `.deb` / `.rpm` are **not** updatable via this plugin.

## Migration from v1

- v1 had updater config under `tauri.updater` (top-level); v2 moves it under `plugins.updater`.
- v1 manifest used `signature` per-platform identically; v2 archive formats changed (NSIS uses `.nsis.zip`).
- Set `bundle.createUpdaterArtifacts: "v1Compatible"` during transition to emit both v1- and v2-compatible artifacts.
