# Code Signing and Notarization

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical references:
- https://v2.tauri.app/distribute/sign/windows/
- https://v2.tauri.app/distribute/sign/macos/
- https://v2.tauri.app/distribute/sign/linux/

Two distinct concerns to keep separated:

1. **OS code signing** — proves the binary's publisher to the OS (Authenticode / Apple notary / GPG). Required to avoid SmartScreen / Gatekeeper warnings.
2. **Updater signing** — Tauri-internal ed25519 signature on the updater archive. Independent of OS signing. Covered in `04-updater.md`.

## Windows — Authenticode

### Certificate Sources

- **OV (Organisation Validated)** — software-based, signs from disk. Cheaper but SmartScreen reputation must be earned.
- **EV (Extended Validation)** — hardware token (eToken) or cloud HSM (Azure Key Vault, DigiCert KeyLocker, SSL.com eSigner). Instant SmartScreen reputation. Required for kernel drivers.

Since June 2023 all new code-signing certs must reside on FIPS 140-2 hardware — there is effectively no "OV-on-disk" option for new issuance.

### Signing Approaches

**1. Built-in (`signtool` via config):**

```json
"bundle": {
  "windows": {
    "certificateThumbprint": "A1B2C3...",
    "digestAlgorithm": "sha256",
    "timestampUrl": "http://timestamp.digicert.com",
    "tsp": false
  }
}
```

Tauri invokes `signtool sign /sha1 <thumb> /fd sha256 /tr <ts> /td sha256 <file>` against:
- The compiled `.exe`
- The `.msi` (after WiX builds it)
- The `-setup.exe` (after NSIS builds it)
- Sub-binaries (sidecars, WebView2 fixed runtime libs if used)

The cert must be importable on the build host (in `Cert:\CurrentUser\My`). For HSM tokens the token driver must be loaded and unlocked.

**2. Custom sign command (`bundle.windows.signCommand`):**

```json
"bundle": {
  "windows": {
    "signCommand": "AzureSignTool sign -kvu %AZURE_KV_URL% -kvi %AZURE_CLIENT_ID% -kvs %AZURE_CLIENT_SECRET% -kvc %AZURE_CERT_NAME% -tr http://timestamp.digicert.com -td sha256 %1"
  }
}
```

`%1` is replaced with each artifact path. Useful for cloud-HSM workflows (Azure Key Vault → `AzureSignTool`, DigiCert KeyLocker → `smctl`, SSL.com eSigner → `CodeSignTool`).

### Timestamping

Always set `timestampUrl`. Without it, the signature becomes invalid the day the cert expires. Common URLs:

- `http://timestamp.digicert.com`
- `http://timestamp.sectigo.com`
- `http://timestamp.globalsign.com/tsa/r6advanced1`

### MSIX / Microsoft Store

Not natively bundled by `tauri-bundler`. Workflow: build `.msi` → wrap with `MSIX Packaging Tool` or Advanced Installer → sign and submit.

## macOS — `codesign` + `notarytool`

### Certificate Types

Issued via Apple Developer Program ($99/year):
- **Developer ID Application** — distribute outside the App Store. Required for notarization.
- **Developer ID Installer** — sign `.pkg` (Tauri uses `.dmg`, so usually unused).
- **Apple Distribution / Mac App Store** — App Store only.

### Environment Variables Tauri Reads

```
APPLE_SIGNING_IDENTITY="Developer ID Application: Acme Inc (TEAMID)"
APPLE_CERTIFICATE="<base64 of .p12>"           # used in CI to import on the fly
APPLE_CERTIFICATE_PASSWORD="..."
APPLE_ID="dev@acme.com"
APPLE_PASSWORD="<app-specific-password>"        # appleid.apple.com → app-specific
APPLE_TEAM_ID="TEAMID"
# OR App Store Connect API key (preferred in CI):
APPLE_API_KEY="ABCDEF1234"
APPLE_API_ISSUER="00000000-0000-0000-0000-000000000000"
APPLE_API_KEY_PATH="/path/to/AuthKey_ABCDEF1234.p8"
```

### Pipeline

1. Cargo produces the binary.
2. Tauri assembles `Carbon.app` and runs:
   ```
   codesign --force --options runtime --timestamp \
            --sign "Developer ID Application: Acme (TEAMID)" \
            --entitlements src-tauri/entitlements.plist \
            --deep Carbon.app
   ```
   `--options runtime` enables the **Hardened Runtime** (required for notarization). `bundle.macOS.hardenedRuntime: true` is the default.
3. `.dmg` is built and signed.
4. If Apple credentials are present, Tauri runs `xcrun notarytool submit Carbon.dmg --wait` and on success `xcrun stapler staple Carbon.dmg`.

### Entitlements

Minimal `entitlements.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>com.apple.security.cs.allow-jit</key><true/>
  <key>com.apple.security.cs.allow-unsigned-executable-memory</key><true/>
  <key>com.apple.security.cs.disable-library-validation</key><true/>
  <key>com.apple.security.network.client</key><true/>
</dict></plist>
```

Adjust for your needs (camera, microphone, Apple Events, sandboxing). Add corresponding `Info.plist` `NSCameraUsageDescription` strings — missing usage strings cause runtime crashes.

### Universal Binaries

Build once with `--target universal-apple-darwin`. `tauri-bundler` runs `lipo` to merge x86_64 and aarch64 binaries.

## Linux

There is no centralised signing system. Options:

- **GPG-sign `.deb` repositories** — `dpkg-sig --sign builder package.deb`, then publish with a signed `Release` file in an `apt` repository (`reprepro` or `aptly`).
- **GPG-sign `.rpm`** — `rpm --addsign package.rpm`, requires `~/.rpmmacros` configured with `%_gpg_name`.
- **AppImage** — `appimagetool --sign` embeds a GPG signature inside the AppImage; user verifies via `appimagetool --verify`.
- **Flathub / Snap Store** — those repositories handle signing on submission.

Tauri's `tauri-bundler` does not run any of these automatically. Drive them from CI as a post-build step.

### Updater on Linux

The Tauri ed25519 updater signature (independent of GPG) covers the AppImage `.tar.gz` updater archive — that is the only Linux updater path supported.
