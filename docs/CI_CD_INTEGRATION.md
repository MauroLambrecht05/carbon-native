# CI/CD Release Pipeline & S3/R2 Integration

## Overview

Complete production-ready CI/CD pipeline for building, signing, and distributing Carbon updates across Windows, macOS, and Linux.

**Pipeline Flow:**
```
Code → Build → Generate Installers → Code Sign → Create Manifest → Upload → Publish
```

## Components

### 1. S3/R2 Upload Handler (`cli/src/commands/s3-upload.ts`)

Handles artifact upload and manifest distribution to AWS S3 or Cloudflare R2.

**Features:**
- Multi-platform binary upload
- Manifest + signature upload
- Resumable uploads with progress reporting
- Environment-based credentials (no hardcoding)
- Support for custom endpoints (R2)

**Configuration:**
```typescript
interface S3Config {
  type: "s3" | "r2";
  bucket: string;
  prefix: string;
  region?: string;
  endpoint?: string; // For R2: https://account.r2.cloudflarestorage.com
}
```

**Environment Variables:**
```bash
# AWS S3
export AWS_ACCESS_KEY_ID="YOUR_KEY"
export AWS_SECRET_ACCESS_KEY="YOUR_SECRET"

# Cloudflare R2
export R2_ACCESS_KEY_ID="YOUR_KEY"
export R2_SECRET_ACCESS_KEY="YOUR_SECRET"
```

**Usage:**
```typescript
const result = await uploadToS3(
  {
    type: "s3",
    bucket: "carbon-releases",
    prefix: "my-app/",
    region: "us-east-1"
  },
  "./dist/app-2.0.0-x64.exe",
  "releases/2.0.0/app-2.0.0-x64.exe"
);

console.log(result.url); // https://carbon-releases.s3.us-east-1.amazonaws.com/...
```

### 2. Windows Code Signing (`scripts/ci/sign-windows.ps1`)

Authenticode code signing using `signtool.exe` from Windows SDK.

**Features:**
- Automatic Windows SDK detection
- Timestamp server integration (DigiCert)
- Signature verification
- Custom sign_command support (from carbon.toml)

**Requirements:**
- Windows SDK installed (includes signtool.exe)
- Valid code signing certificate (.pfx)
- Certificate password

**Environment Variables:**
```bash
CARBON_CERT_PATH=C:\path\to\cert.pfx
CARBON_CERT_PASSWORD=your_password
CARBON_TIMESTAMP_SERVER=http://timestamp.digicert.com
```

**Usage:**
```powershell
.\sign-windows.ps1 -File "dist\carbon-mini.exe"
```

**Custom Command (carbon.toml):**
```toml
[signer.windows]
sign_command = "signtool sign /fd SHA256 /tr http://timestamp.digicert.com /f cert.pfx /p $env:PASS $FILE"
```

### 3. macOS Code Signing (`scripts/ci/sign-macos.sh`)

Gatekeeper code signing and notarization via `codesign` + `notarytool`.

**Features:**
- Bottom-up signing (frameworks → binary → .app)
- Entitlements support
- Runtime hardening flags
- Notarization automation

**Requirements:**
- macOS 11+ with Xcode Command Line Tools
- Apple Developer ID certificate
- Apple ID + App-specific password
- Team ID

**Environment Variables:**
```bash
CARBON_DEVELOPER_ID="Developer ID Application: Company Name (TEAM_ID)"
CARBON_ENTITLEMENTS=./scripts/macos-entitlements.plist
```

**Usage:**
```bash
./sign-macos.sh dist/carbon-mini.app
```

### 4. macOS Notarization (`scripts/ci/notarize-poll.sh`)

Submits to Apple Notary Service and polls for approval.

**Features:**
- Automatic submission and polling
- Detailed rejection logs
- Stapling on approval
- 10-minute timeout with retries

**Environment Variables:**
```bash
CARBON_APPLE_ID=your.email@example.com
CARBON_APP_PASSWORD=abcd-efgh-ijkl-mnop  # App-specific password (not full iCloud password)
CARBON_TEAM_ID=ABCD12EF45
```

**Usage:**
```bash
./notarize-poll.sh dist/carbon-mini.app
```

### 5. Release Pipeline Orchestration

#### macOS / Linux
```bash
./scripts/ci/release-pipeline.sh \
  --version 2.0.0 \
  --channel stable \
  --platforms windows-x86_64,macos-arm64,linux-x86_64
```

#### Windows
```powershell
.\scripts\ci\release-pipeline.ps1 `
  -Version "2.0.0" `
  -Channel "stable" `
  -Platforms @("windows-x86_64", "windows-arm64")
```

**Flags:**
- `--dry-run`: Preview what would happen without executing
- `--skip-build`: Use pre-built binaries
- `--skip-sign`: Skip code signing
- `--skip-upload`: Skip S3/R2 upload

## Configuration

### carbon.toml Extensions

Add these sections to your `carbon.toml`:

```toml
# Update distribution
[updater]
enabled = true
pubkey = "MCowBQYDK2VwAyEA..."  # Ed25519 public key (base64)
url = "https://updates.example.com/manifest.json"
channel = "stable"

# S3/R2 upload destination
[publish.destination]
type = "s3"  # or "r2"
bucket = "carbon-releases"
prefix = "my-app/"
region = "us-east-1"
# For R2: endpoint = "https://account.r2.cloudflarestorage.com"

# Code signing commands
[signer.windows]
type = "command"
sign_command = "signtool sign /fd SHA256 /tr http://timestamp.digicert.com /f cert.pfx /p $env:PASS $FILE"
verify_command = "signtool verify /pa $FILE"

[signer.macos]
type = "command"
sign_command = "codesign --force --options runtime --timestamp --sign \"Developer ID\" $FILE"
verify_command = "codesign --verify --strict $FILE"

[signer.linux]
type = "command"
sign_command = "gpg --detach-sign --armor $FILE"
verify_command = "gpg --verify $FILE.sig $FILE"

[toolchain]
zig = "0.13.0"
```

## CI/CD Pipeline Integration

### GitHub Actions Example

```yaml
name: Release Pipeline

on:
  push:
    tags:
      - 'v*'

jobs:
  release:
    strategy:
      matrix:
        include:
          - os: ubuntu-latest
            target: linux-x86_64
          - os: macos-latest
            target: macos-arm64
          - os: windows-latest
            target: windows-x86_64

    runs-on: ${{ matrix.os }}

    steps:
      - uses: actions/checkout@v3

      - name: Setup Rust
        uses: dtolnay/rust-toolchain@stable
        with:
          toolchain: 1.86

      - name: Setup Zig
        uses: mlugg/setup-zig@v1
        with:
          version: 0.13.0

      - name: Build
        run: cargo zigbuild --release --target ${{ matrix.target }}

      - name: Generate Installers
        run: |
          if [[ "${{ matrix.os }}" == "windows-latest" ]]; then
            bun run carbon bundle --target nsis
          elif [[ "${{ matrix.os }}" == "macos-latest" ]]; then
            bun run carbon bundle --target dmg
          else
            bun run carbon bundle --target appimage
          fi

      - name: Sign Code
        env:
          CARBON_CERT_PATH: ${{ secrets.CARBON_CERT_PATH }}
          CARBON_CERT_PASSWORD: ${{ secrets.CARBON_CERT_PASSWORD }}
          CARBON_DEVELOPER_ID: ${{ secrets.CARBON_DEVELOPER_ID }}
          CARBON_APPLE_ID: ${{ secrets.CARBON_APPLE_ID }}
          CARBON_APP_PASSWORD: ${{ secrets.CARBON_APP_PASSWORD }}
        run: |
          if [[ "${{ matrix.os }}" == "windows-latest" ]]; then
            ./scripts/ci/sign-windows.ps1 -File "dist\*.exe"
          elif [[ "${{ matrix.os }}" == "macos-latest" ]]; then
            ./scripts/ci/sign-macos.sh dist/*.app
            ./scripts/ci/notarize-poll.sh dist/*.app
          else
            gpg --detach-sign dist/*
          fi

      - name: Create Manifest
        run: |
          bun run carbon signer sign dist/manifest.json

      - name: Upload to S3/R2
        env:
          AWS_ACCESS_KEY_ID: ${{ secrets.AWS_ACCESS_KEY_ID }}
          AWS_SECRET_ACCESS_KEY: ${{ secrets.AWS_SECRET_ACCESS_KEY }}
        run: |
          bun run carbon publish app \
            --version ${{ github.ref_name }} \
            --channel stable \
            --rollout 10

      - name: Notify Deployment
        run: |
          # Slack notification, metrics tracking, etc.
```

### GitLab CI Example

```yaml
stages:
  - build
  - sign
  - upload
  - publish

variables:
  RUST_TOOLCHAIN: 1.86
  ZIG_VERSION: 0.13.0

before_script:
  - rustup toolchain install $RUST_TOOLCHAIN
  - rustup default $RUST_TOOLCHAIN

build:windows:
  stage: build
  image: windows/servercore:ltsc2022
  script:
    - cargo zigbuild --release --target x86_64-pc-windows-gnu
    - bun run carbon bundle --target nsis
  artifacts:
    paths:
      - dist/carbon-mini.exe
      - dist/installer*.nsi

build:macos:
  stage: build
  image: macos-latest
  script:
    - cargo zigbuild --release --target aarch64-apple-darwin
    - bun run carbon bundle --target dmg
  artifacts:
    paths:
      - dist/*.dmg

sign:windows:
  stage: sign
  needs: ["build:windows"]
  script:
    - .\scripts\ci\sign-windows.ps1 -File dist\carbon-mini.exe
  only:
    - tags

sign:macos:
  stage: sign
  needs: ["build:macos"]
  script:
    - ./scripts/ci/sign-macos.sh dist/*.app
    - ./scripts/ci/notarize-poll.sh dist/*.app
  only:
    - tags

upload:
  stage: upload
  needs: ["sign:windows", "sign:macos"]
  script:
    - bun run carbon publish app --version $CI_COMMIT_TAG --channel stable
  only:
    - tags

publish:
  stage: publish
  script:
    - bun run carbon publish status --channel stable
  only:
    - tags
```

## Credential Management

### Secure Storage

**GitHub Secrets:**
```
CARBON_CERT_PATH          # Base64-encoded certificate
CARBON_CERT_PASSWORD      # Certificate password
CARBON_DEVELOPER_ID       # macOS Team ID
CARBON_APPLE_ID          # Apple email
CARBON_APP_PASSWORD      # App-specific password
AWS_ACCESS_KEY_ID        # AWS credentials
AWS_SECRET_ACCESS_KEY
```

**Local Development:**
```bash
# .env.local (never commit!)
export CARBON_CERT_PATH=~/.carbon/cert.pfx
export CARBON_CERT_PASSWORD=your_password
export AWS_ACCESS_KEY_ID=AKIA...
export AWS_SECRET_ACCESS_KEY=...

source .env.local
./scripts/ci/release-pipeline.sh --version 2.0.0
```

## Rollout Strategy

### Staged Deployment

```toml
[updater]
enabled = true
rollout = 10  # 10% of users on day 1
```

**Phase 1: Canary (10%)**
- Deploy to 10% of user base
- Monitor: crash rates, error logs, metrics
- Duration: 24 hours

**Phase 2: Ramp (50%)**
- Increase to 50%
- Continue monitoring
- Duration: 24 hours

**Phase 3: Release (100%)**
- Full deployment
- Final monitoring
- Ready for public announcement

### Emergency Rollback

If issues detected:

```bash
# Yank version (prevent new installations)
bun run carbon publish yank 2.0.0 --channel stable --auto-rollback

# Existing users still on 2.0.0 will:
# 1. Fetch stop-list
# 2. See 2.0.0 is yanked
# 3. Download previous version (1.2.3)
# 4. Atomically swap partitions
```

## Monitoring & Alerting

### Metrics to Track

- **Update Adoption**: % of users on latest version
- **Crash Rates**: Crashes per 1000 launches
- **Rollback Rate**: % of updates that trigger rollback
- **Download Success**: % of updates downloaded successfully
- **Signature Verification**: % of manifest verifications that pass

### Example Prometheus Queries

```promql
# Update adoption rate
histogram_quantile(0.95, rate(carbon_update_version_count[1h]))

# Crash rate trend
rate(carbon_crash_count[1h])

# Rollback triggers
increase(carbon_rollback_triggered[1h])
```

## Testing

### Local Testing

```bash
# Test manifest signing
bun run carbon signer sign /tmp/test-manifest.json \
  --key ~/.carbon/keys/default.key

# Test installer generation
bun run carbon bundle --target nsis --version 2.0.0 --dry-run

# Test S3 upload (dry-run)
bun run carbon publish app --version 2.0.0 --dry-run

# Test complete pipeline
./scripts/ci/release-pipeline.sh \
  --version 2.0.0 \
  --channel staging \
  --dry-run
```

### End-to-End Test

```bash
# 1. Create test key
bun run carbon signer generate --name test-key

# 2. Create test manifest
cat > test-manifest.json << EOF
{
  "version": "2.0.0",
  "channel": "test",
  "platforms": {
    "windows-x86_64": {
      "url": "https://releases.example.com/app-2.0.0-x64.exe",
      "sha256": "...",
      "signature": ""
    }
  }
}
EOF

# 3. Sign manifest
bun run carbon signer sign test-manifest.json --key test-key

# 4. Verify signature
bun run carbon signer verify test-manifest.json --sig test-manifest.sig --pubkey test-key.pub

# 5. Upload (dry-run)
bun run carbon publish app --version 2.0.0 --dry-run
```

## Troubleshooting

### Windows Signing Issues

```powershell
# Find signtool
Get-Command signtool.exe

# Test certificate
certutil -verify -urlfetch cert.pfx

# Test signature
signtool verify /pa carbon-mini.exe
```

### macOS Signing Issues

```bash
# Check certificate
security find-identity -p codesigning

# Verify signature
codesign --verify --verbose carbon-mini.app

# Check notarization status
xcrun notarytool info REQUEST_UUID \
  --apple-id your@email.com \
  --password app_password \
  --team-id TEAM_ID
```

### S3 Upload Issues

```bash
# Test credentials
aws sts get-caller-identity

# List bucket contents
aws s3 ls s3://carbon-releases/

# Upload test file
aws s3 cp test.txt s3://carbon-releases/test.txt --acl public-read
```

## Production Checklist

- [ ] Certificate stored securely (never commit to git)
- [ ] S3/R2 bucket created with versioning enabled
- [ ] IAM user created with minimal S3 permissions
- [ ] Apple Developer ID certificate installed
- [ ] GitHub/GitLab secrets configured
- [ ] Slack/PagerDuty alerts set up
- [ ] Metrics dashboard created (Prometheus/Grafana)
- [ ] Runbooks written for rollback procedures
- [ ] Legal review of privacy/tracking policies
- [ ] Support team trained on version management
- [ ] Documentation updated for end users
- [ ] Dry-run test successful
- [ ] Canary rollout completed (10% monitored 24h)

## Next Steps

1. **Configure CI/CD**: Set up GitHub Actions or GitLab CI
2. **Test Locally**: Run release-pipeline with --dry-run
3. **Create Test Release**: Deploy to staging channel
4. **Monitor Metrics**: Track adoption and crash rates
5. **Go Live**: Deploy to stable channel with 10% rollout
6. **Scale Rollout**: Increase to 100% after monitoring period

---

**Ready for production distribution!** 🚀
