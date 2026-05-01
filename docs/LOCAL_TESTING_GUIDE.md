# Local Release Pipeline Testing

Test the complete release pipeline locally before pushing to GitHub Actions.

## Prerequisites

```bash
# Ensure all signing tools are available
bun run carbon doctor

# Expected output:
# ✓ zig 0.13.0
# ✓ cargo-zigbuild
# ✓ gpg
# (Windows) ✓ signtool
# (macOS) ✓ codesign, notarytool
```

---

## Phase 1: Build and Bundle

### Build Release Binary

```bash
cd runtimes/mini
cargo zigbuild --release --target x86_64-pc-windows-gnu  # Windows
cargo zigbuild --release --target aarch64-apple-darwin   # macOS
cargo zigbuild --release --target x86_64-unknown-linux-gnu # Linux
cd ../..
```

### Generate Installer

```bash
# Windows
bun run carbon bundle --target nsis --version 0.1.0

# macOS
bun run carbon bundle --target dmg --version 0.1.0

# Linux
bun run carbon bundle --target appimage --version 0.1.0
```

Check `dist/` directory for generated installers.

---

## Phase 2: Code Signing

### Windows Authenticode

```powershell
# Setup credentials
$env:CARBON_CERT_PATH = "C:\path\to\cert.pfx"
$env:CARBON_CERT_PASSWORD = "your_password"

# Run signing script (test mode)
.\scripts\ci\sign-windows.ps1 -File "dist\carbon-mini.exe"

# Verify signature
signtool verify /pa dist\carbon-mini.exe
```

### macOS Gatekeeper

```bash
export CARBON_DEVELOPER_ID="Developer ID Application: Company Name (TEAM_ID)"
export CARBON_ENTITLEMENTS="./scripts/macos-entitlements.plist"

chmod +x ./scripts/ci/sign-macos.sh
./scripts/ci/sign-macos.sh dist/carbon-mini.app

# Verify signature
codesign --verify --strict dist/carbon-mini.app
```

### macOS Notarization

```bash
export CARBON_APPLE_ID="your.email@example.com"
export CARBON_APP_PASSWORD="abcd-efgh-ijkl-mnop"  # App-specific password
export CARBON_TEAM_ID="ABCD12EF45"

chmod +x ./scripts/ci/notarize-poll.sh
./scripts/ci/notarize-poll.sh dist/carbon-mini.app

# Wait for notarization to complete (5-10 minutes)
```

### Linux GPG

```bash
gpg --detach-sign --armor dist/carbon-mini
gpg --verify dist/carbon-mini.sig dist/carbon-mini
```

---

## Phase 3: Manifest and Signing

### Generate Test Key (First Time Only)

```bash
bun run carbon signer generate --name release-test --out ~/.carbon/keys/
```

Creates:
- `~/.carbon/keys/release-test.pub` (public key)
- `~/.carbon/keys/release-test.key` (encrypted private key)

You'll be prompted for a password to encrypt the key.

### Create and Sign Manifest

```bash
# Build manifest for all platforms
cat > dist/manifest.json << 'EOF'
{
  "version": "0.1.0",
  "pub_date": "2026-05-01T12:00:00Z",
  "channel": "stable",
  "notes": "Test release",
  "min_version": "0.0.1",
  "rollout": 10,
  "keyring": {
    "primary": "MCowBQYDK2VwAyEA...",
    "secondary": null,
    "secondary_signed_by_primary": null,
    "validity_window_days": 365
  },
  "platforms": {
    "windows-x86_64": {
      "url": "https://releases.example.com/stable/0.1.0/carbon-mini-x86_64.exe",
      "signature": "",
      "sha256": ""
    },
    "macos-arm64": {
      "url": "https://releases.example.com/stable/0.1.0/carbon-mini-arm64.dmg",
      "signature": "",
      "sha256": ""
    },
    "linux-x86_64": {
      "url": "https://releases.example.com/stable/0.1.0/carbon-mini-x86_64.AppImage",
      "signature": "",
      "sha256": ""
    }
  }
}
EOF

# Sign the manifest
bun run carbon signer sign dist/manifest.json \
  --key ~/.carbon/keys/release-test.key

# Verify the signature
bun run carbon signer verify dist/manifest.json \
  --sig dist/manifest.json.sig \
  --pubkey ~/.carbon/keys/release-test.pub
```

---

## Phase 4: S3/R2 Upload (Dry-Run)

### Configure S3 Credentials

```bash
# Local testing (use dummy values)
export AWS_ACCESS_KEY_ID="test_key"
export AWS_SECRET_ACCESS_KEY="test_secret"
export AWS_REGION="us-east-1"

# Or for real S3:
export AWS_ACCESS_KEY_ID="AKIA..."
export AWS_SECRET_ACCESS_KEY="..."
```

### Test Upload (Dry-Run)

```bash
# Test without uploading
bun run carbon publish app \
  --version 0.1.0 \
  --channel stable \
  --input dist/ \
  --dry-run

# Expected output: manifest JSON + intended S3 paths, no actual upload
```

### Real Upload

```bash
# Upload to S3 with 10% rollout
bun run carbon publish app \
  --version 0.1.0 \
  --channel stable \
  --input dist/ \
  --rollout 10

# Check S3 contents
aws s3 ls s3://carbon-releases/stable/0.1.0/
```

---

## Phase 5: Release Pipeline Script

### Full Local Pipeline (Bash/macOS/Linux)

```bash
# Test dry-run (no actual build/sign/upload)
./scripts/ci/release-pipeline.sh \
  --version 0.1.0 \
  --channel stable \
  --dry-run

# Real build (but skip signing)
./scripts/ci/release-pipeline.sh \
  --version 0.1.0 \
  --channel stable \
  --skip-sign

# Complete pipeline
./scripts/ci/release-pipeline.sh \
  --version 0.1.0 \
  --channel stable
```

### Full Local Pipeline (Windows PowerShell)

```powershell
# Test dry-run
.\scripts\ci\release-pipeline.ps1 `
  -Version "0.1.0" `
  -Channel "stable" `
  -DryRun

# Complete pipeline
.\scripts\ci\release-pipeline.ps1 `
  -Version "0.1.0" `
  -Channel "stable"
```

---

## Phase 6: Verify Rollout

### Check Manifest

```bash
# Download and verify signed manifest
curl -s https://releases.example.com/stable/0.1.0/manifest.json | \
  bun run carbon signer verify - \
    --sig manifest.json.sig \
    --pubkey ~/.carbon/keys/release-test.pub
```

### Check Adoption Metrics

```bash
# View rollout status
bun run carbon publish status --channel stable

# Expected output:
# - Current version: 0.1.0
# - Rollout: 10%
# - Adoption rate: X%
# - Crash rate: X per 1000
```

### Simulate Rollback

```bash
# Mark version as yanked
bun run carbon publish yank 0.1.0 --channel stable

# Existing users will automatically downgrade to previous version
```

---

## Troubleshooting

### "signtool not found" (Windows)

```powershell
# Activate MSVC first
.\scripts\activate-msvc.ps1

# Verify Windows SDK is in PATH
Get-Command signtool.exe

# If not found, install Windows SDK from:
# https://developer.microsoft.com/en-us/windows/downloads/windows-sdk/
```

### "codesign not available" (macOS)

```bash
# Check for Xcode Command Line Tools
xcode-select -p

# If missing, install:
xcode-select --install
```

### S3 Upload Fails

```bash
# Test AWS credentials
aws sts get-caller-identity

# Check bucket exists
aws s3 ls s3://carbon-releases/

# Check IAM permissions
aws iam get-user-policy --user-name <username> --policy-name <policy>
```

### Notarization Timeout

macOS notarization can take 5-10 minutes or longer. If timeout occurs:

1. Check status manually:
   ```bash
   xcrun notarytool info REQUEST_UUID \
     --apple-id your@email.com \
     --password app_password \
     --team-id TEAM_ID
   ```

2. If approved, staple manually:
   ```bash
   xcrun stapler staple dist/carbon-mini.app
   ```

---

## Testing Checklist

- [ ] Build succeeds for all platforms
- [ ] Installers generate without errors
- [ ] Code signing works (all platforms)
- [ ] Manifest generates and signs correctly
- [ ] S3/R2 upload works with real credentials
- [ ] Rollout bucketing works (consistent bucketing for same installation_id)
- [ ] Rollback mechanism triggers on >3 crashes
- [ ] Stop-list yanking prevents updates

---

## Next Step: GitHub Actions

Once all local tests pass:

1. Configure GitHub Secrets (see `GITHUB_SETUP.md`)
2. Create a test tag: `git tag v0.1.0-test`
3. Push to trigger workflow: `git push origin v0.1.0-test`
4. Monitor at: https://github.com/your-org/carbon-native/actions

---

Ready to go live! 🚀
