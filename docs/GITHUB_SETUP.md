# GitHub Actions Setup Guide

Complete setup guide for configuring the Carbon release pipeline with GitHub Actions.

## Overview

The release workflow (`.github/workflows/release.yml`) automatically builds, signs, and distributes Carbon updates when you push a Git tag (e.g., `v2.0.0`).

**Workflow stages:**
1. **Build Matrix** — Builds for Windows, macOS, and Linux in parallel
2. **Code Signing** — Platform-specific signing (Authenticode, Gatekeeper, GPG)
3. **Publish** — Uploads to S3/R2, creates GitHub Release
4. **Canary Deploy** — Monitors 10% rollout for 24 hours

---

## GitHub Secrets Configuration

Go to your repository **Settings → Secrets and variables → Actions** and add these secrets:

### Code Signing

#### Windows Authenticode
- **CARBON_CERT_PATH** (base64-encoded .pfx file)
  ```bash
  # On local machine with cert.pfx:
  cat cert.pfx | base64 > cert.pfx.base64
  # Copy contents to GitHub Secret
  ```
- **CARBON_CERT_PASSWORD** — PFX file password

#### macOS Gatekeeper
- **CARBON_DEVELOPER_ID** — e.g., `Developer ID Application: Company Name (TEAM_ID)`
- **CARBON_APPLE_ID** — Apple Developer email
- **CARBON_APP_PASSWORD** — App-specific password (NOT full iCloud password)
  - Generate at [appleid.apple.com](https://appleid.apple.com)
  - Settings → Security → App-Specific Passwords
- **CARBON_TEAM_ID** — Apple Team ID (10 alphanumeric characters)

### AWS S3/Cloudflare R2

- **AWS_ACCESS_KEY_ID** — AWS IAM user or R2 API token ID
- **AWS_SECRET_ACCESS_KEY** — AWS IAM user secret or R2 API token secret

### Optional Notifications

- **SLACK_WEBHOOK** — Slack incoming webhook URL for release notifications

---

## Encoding Secrets

### Windows Certificate (Authenticode)

```bash
# macOS/Linux
base64 -i cert.pfx | pbcopy    # Copy to clipboard

# Windows PowerShell
$cert = Get-Content -AsByteStream -Path "cert.pfx"
$b64 = [Convert]::ToBase64String($cert)
$b64 | Set-Clipboard
```

Then paste into **CARBON_CERT_PATH** secret.

### Environment Variables

Secrets are automatically exposed as environment variables in the workflow:
```yaml
env:
  CARBON_CERT_PATH: ${{ secrets.CARBON_CERT_PATH }}
  AWS_ACCESS_KEY_ID: ${{ secrets.AWS_ACCESS_KEY_ID }}
```

---

## Triggering a Release

### Create a Release Tag

```bash
git tag -a v2.0.0 -m "Release version 2.0.0"
git push origin v2.0.0
```

GitHub Actions will immediately start the release workflow.

### Tag Naming

- **Stable**: `v2.0.0`, `v2.1.0`
- **Beta**: `v2.0.0-beta.1`, `v2.0.0-beta.2`
- **Alpha**: `v2.0.0-alpha.1`

The workflow automatically marks beta/alpha releases as GitHub pre-releases.

---

## Workflow Stages

### Stage 1: Build Matrix (15-30 min)

Runs in parallel for all three platforms:

```
Windows: cargo zigbuild → NSIS installer → signtool sign
macOS:   cargo zigbuild → DMG installer  → codesign + notarize
Linux:   cargo zigbuild → AppImage        → gpg sign
```

Artifacts uploaded to **Actions → Build artifacts** for inspection.

### Stage 2: Code Signing

**Windows:**
- Decodes base64 certificate
- Runs `signtool sign /fd SHA256 /tr http://timestamp.digicert.com`
- Verifies signature with `signtool verify /pa`

**macOS:**
- Calls `./scripts/ci/sign-macos.sh` for Gatekeeper signing
- Calls `./scripts/ci/notarize-poll.sh` for Apple Notarization
- Polls Apple's notary service for up to 10 minutes

**Linux:**
- Runs `gpg --detach-sign --armor` (if GPG configured)
- Marked `continue-on-error: true` since GPG is optional

### Stage 3: Publish

- Downloads all platform artifacts
- Organizes into `releases/v2.0.0/` directory
- Uploads to S3/R2 via `carbon publish app --rollout 10`
- Creates GitHub Release with all installer binaries

### Stage 4: Canary Deploy

Starts the 10% canary rollout:
- Monitoring placeholder (real implementation queries Prometheus)
- Logs status via `carbon publish status`
- Ready to increase rollout to 50% after 24h observation

---

## Monitoring & Rollout

### Day 1 (10% Canary)
```bash
# View adoption rate
bun run carbon publish status --channel stable

# Watch for crashes in your telemetry dashboard
# If issues: manually yank version
bun run carbon publish yank v2.0.0 --channel stable --auto-rollback
```

### Day 2 (50% Ramp)
```bash
# Increase to 50%
bun run carbon publish rollout v2.0.0 --channel stable --percentage 50
```

### Day 3 (100% Release)
```bash
# Full deployment
bun run carbon publish rollout v2.0.0 --channel stable --percentage 100
```

---

## Emergency Rollback

If critical bugs discovered:

```bash
# Yank current version
bun run carbon publish yank v2.0.0 --channel stable --auto-rollback

# Users on v2.0.0 will:
# 1. Fetch stop-list
# 2. See v2.0.0 is yanked
# 3. Automatically downgrade to previous version (v1.2.3)
# 4. Atomically swap partitions
```

Rollback is automatic — no forced push needed.

---

## Troubleshooting

### Certificate Issues (Windows)

```powershell
# Verify base64 encoding
$cert = [Convert]::FromBase64String("YOUR_SECRET_VALUE")
[IO.File]::WriteAllBytes("test.pfx", $cert)
certutil -verify -urlfetch test.pfx
```

### Notarization Timeout (macOS)

Apple's notary service sometimes takes >10 minutes. Increase polling timeout in `scripts/ci/notarize-poll.sh`:

```bash
MAX_ATTEMPTS=240  # 2 hours instead of 1
POLL_INTERVAL=30   # 30 seconds between checks
```

Then commit and retry the workflow.

### S3 Upload Fails

Verify IAM permissions. User must have:
```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": [
        "s3:PutObject",
        "s3:GetObject",
        "s3:ListBucket"
      ],
      "Resource": [
        "arn:aws:s3:::carbon-releases",
        "arn:aws:s3:::carbon-releases/*"
      ]
    }
  ]
}
```

Test locally:
```bash
export AWS_ACCESS_KEY_ID="..."
export AWS_SECRET_ACCESS_KEY="..."
aws s3 ls s3://carbon-releases/
aws s3 cp test.txt s3://carbon-releases/test.txt
```

---

## Configuration

### carbon.toml

The workflow reads release metadata from `carbon.toml`:

```toml
[publish.destination]
type = "s3"
bucket = "carbon-releases"
prefix = "my-app/"
region = "us-east-1"

[updater]
enabled = true
pubkey = "MCowBQYDK2VwAyEA..."
url = "https://updates.example.com/manifest.json"
channel = "stable"

[toolchain]
zig = "0.13.0"
```

Ensure `[publish.destination]` matches your S3 bucket configuration.

---

## Advanced: Custom Rollout Strategy

To implement a different staged rollout (e.g., 5% → 25% → 100%):

1. Modify `.github/workflows/release.yml` `canary-deploy` job
2. Change rollout percentages in `carbon publish` commands
3. Adjust monitoring duration based on your risk tolerance

Example for high-availability app:

```yaml
canary-deploy:
  # Day 1: 5% canary
  # Day 2: 25% early adopters
  # Day 3: 100% full release
```

---

## Next Steps

1. ✅ Set up GitHub Secrets (see above)
2. ✅ Test with `--dry-run` locally
3. ✅ Create a release tag: `git tag v0.1.0`
4. ✅ Push tag to trigger workflow: `git push origin v0.1.0`
5. ✅ Monitor workflow execution in **Actions** tab
6. ✅ Watch crash rates for 24 hours (canary phase)
7. ✅ Increase rollout percentages as confidence grows

---

## Production Checklist

- [ ] All GitHub Secrets configured
- [ ] Test certificate valid and in correct format (base64)
- [ ] S3 bucket created with versioning enabled
- [ ] IAM user has minimal S3 permissions
- [ ] Apple Developer ID certificate installed locally
- [ ] Mac mini or GitHub-hosted runner ready for macOS builds
- [ ] Slack webhook configured for release notifications
- [ ] Metrics/telemetry dashboard set up
- [ ] Oncall runbook written for emergency rollback
- [ ] Support team trained on version management

---

Ready for production distribution! 🚀
