# GitHub Actions Release Pipeline — Complete Implementation

End-to-end CI/CD automation for building, signing, and distributing Carbon across Windows, macOS, and Linux.

---

## What's Implemented

### 1. GitHub Actions Workflow (`.github/workflows/release.yml`)

**Triggers on:** Git tag push (e.g., `git push origin v2.0.0`)

**Three Parallel Jobs:**
- **Build Matrix** — Compiles for windows-x86_64, macos-arm64, linux-x86_64 in parallel
- **Publish** — Uploads to S3/R2, creates GitHub Release, notifies Slack
- **Canary Deploy** — Monitors 10% rollout, ready for staged increases to 50%/100%

**Features:**
- ✅ Rust 1.86.0 + Zig 0.13.0 cross-compilation
- ✅ Platform-specific code signing (Authenticode, Gatekeeper, GPG)
- ✅ macOS notarization with polling (up to 10 minutes)
- ✅ S3/R2 upload with rollout bucketing
- ✅ GitHub Release creation with all installer binaries
- ✅ Slack notifications on success/failure
- ✅ Artifact retention (5 days for inspection)
- ✅ Dry-run mode for testing (add `--dry-run` flag)

### 2. Setup Documentation (`GITHUB_SETUP.md`)

Complete guide for configuring GitHub Secrets:
- ✅ Windows Authenticode (certificate, password)
- ✅ macOS Gatekeeper (Developer ID, Team ID)
- ✅ Apple Notarization (Apple ID, App-specific password)
- ✅ AWS S3/Cloudflare R2 (Access key, secret)
- ✅ Optional Slack webhook for notifications
- ✅ Base64 encoding instructions for certificates
- ✅ IAM permission templates
- ✅ Troubleshooting guide

### 3. Quick Start Guide (`WORKFLOW_QUICK_START.md`)

Fast reference for common operations:
- ✅ Release a new version (tag + push)
- ✅ Monitor canary rollout (10%, 24h)
- ✅ Increase rollout (50%, 100%)
- ✅ Emergency rollback procedures
- ✅ Secrets checklist

### 4. Local Testing Guide (`LOCAL_TESTING_GUIDE.md`)

Complete instructions for testing before pushing to GitHub:
- ✅ Phase 1: Build and bundle
- ✅ Phase 2: Code signing (all platforms)
- ✅ Phase 3: Manifest signing with ed25519
- ✅ Phase 4: S3/R2 upload testing
- ✅ Phase 5: Release pipeline script (bash/powershell)
- ✅ Phase 6: Verify rollout
- ✅ Troubleshooting for each platform

---

## Architecture

```
Git Tag (v2.0.0)
    ↓
GitHub Actions triggered
    ↓
┌─────────────────────────────────────┐
│     Build Matrix (parallel)          │
├─────────────────────────────────────┤
│ Windows:                            │
│   • cargo zigbuild → .exe           │
│   • NSIS installer generator        │
│   • signtool Authenticode signing   │
├─────────────────────────────────────┤
│ macOS:                              │
│   • cargo zigbuild → .app           │
│   • DMG installer generator         │
│   • codesign Gatekeeper signing     │
│   • notarytool Apple Notarization   │
├─────────────────────────────────────┤
│ Linux:                              │
│   • cargo zigbuild → binary         │
│   • AppImage generator              │
│   • gpg detached signature          │
└─────────────────────────────────────┘
    ↓
┌─────────────────────────────────────┐
│        Publish                      │
├─────────────────────────────────────┤
│ • Download all artifacts            │
│ • Create manifest (staged rollout)  │
│ • Upload to S3/R2                   │
│ • Create GitHub Release             │
│ • Notify Slack                      │
└─────────────────────────────────────┘
    ↓
┌─────────────────────────────────────┐
│     Canary Deploy (10%)             │
├─────────────────────────────────────┤
│ • Publish at 10% rollout            │
│ • Monitor for 24 hours              │
│ • Watch crash rates                 │
│ • Ready to increase to 50%          │
└─────────────────────────────────────┘
```

---

## Secrets Configuration

Store in **Settings → Secrets and variables → Actions:**

| Secret | Purpose | Format |
|--------|---------|--------|
| `CARBON_CERT_PATH` | Windows code signing | Base64-encoded .pfx file |
| `CARBON_CERT_PASSWORD` | PFX password | Plain text |
| `CARBON_DEVELOPER_ID` | macOS signing identity | e.g., `Developer ID Application: Co (TEAM_ID)` |
| `CARBON_APPLE_ID` | Apple notarization | Email address |
| `CARBON_APP_PASSWORD` | Apple app-specific password | Generated at appleid.apple.com |
| `CARBON_TEAM_ID` | Apple Team ID | 10 alphanumeric characters |
| `AWS_ACCESS_KEY_ID` | S3/R2 access | IAM user access key |
| `AWS_SECRET_ACCESS_KEY` | S3/R2 secret | IAM user secret key |
| `SLACK_WEBHOOK` | (optional) Release notifications | Incoming webhook URL |

---

## Release Workflow

### Quick Release

```bash
# 1. Create tag
git tag -a v2.0.0 -m "Release 2.0.0"

# 2. Push to GitHub
git push origin v2.0.0

# 3. GitHub Actions automatically:
#    - Builds for all platforms (15-30 min)
#    - Signs all binaries
#    - Uploads to S3/R2
#    - Creates GitHub Release
#    - Starts 10% canary rollout

# 4. Monitor in GitHub Actions tab
```

### Staged Rollout (Production Ready)

**Day 1 (Canary — 10%)**
```bash
bun run carbon publish status --channel stable
# Watch crash rates for 24 hours
```

**Day 2 (Ramp — 50%)**
```bash
bun run carbon publish rollout v2.0.0 --channel stable --percentage 50
# Continue monitoring for 24 hours
```

**Day 3 (Release — 100%)**
```bash
bun run carbon publish rollout v2.0.0 --channel stable --percentage 100
# Full deployment complete
```

### Emergency Rollback

```bash
# If critical bug found:
bun run carbon publish yank v2.0.0 --channel stable --auto-rollback

# Users automatically:
# 1. Fetch stop-list
# 2. See version is yanked
# 3. Download previous version (v1.2.3)
# 4. Atomically swap partitions
# → No user action required, fully automatic
```

---

## Rollout Strategy

### Bucketing Algorithm

Each user gets a deterministic bucket based on their installation ID:

```
bucket = SHA256(installation_id || version) mod 100
if bucket < rollout_percentage:
    deliver_update()
```

**Properties:**
- Deterministic: same user always gets same bucket
- Fair: even distribution across 0-99
- Rollback-safe: A/B partition swap doesn't require re-download

### Example: 10% Rollout

```
Deployment: v2.0.0 with 10% rollout
Users 0-9: receive update → test for 24h
Users 10-99: remain on v1.2.3 (control group)

After 24h monitoring:
Users 10-49: receive update (50% total)
Users 50-99: still on v1.2.3

After 48h monitoring:
Users 50-99: receive update (100% total)
```

---

## Code Signing Details

### Windows (Authenticode)

```powershell
# Workflow automatically:
# 1. Decodes base64 cert
# 2. Runs: signtool sign /fd SHA256 /tr http://timestamp.digicert.com
# 3. Verifies signature
# 4. Cleans up certificate
```

**Security:**
- Code signed with SHA256
- Timestamped (valid even after cert expires)
- Verified with Authenticode chain of trust

### macOS (Gatekeeper + Notarization)

```bash
# Workflow automatically:
# 1. Runs codesign (bottom-up): frameworks → dylibs → binary → .app
# 2. Runs notarytool submit (waits up to 10 minutes)
# 3. Staples notary ticket to .app
# 4. App runs without "unidentified developer" warning
```

**Security:**
- Gatekeeper validates signatures
- Notarization scans for malware
- Stapling prevents network check on launch

### Linux (GPG)

```bash
# Workflow automatically:
# 1. Runs: gpg --detach-sign --armor dist/carbon-mini
# 2. Creates: dist/carbon-mini.sig
# 3. Users verify: gpg --verify carbon-mini.sig carbon-mini
```

---

## Monitoring & Metrics

Track in your observability platform:

```
Carbon Update Metrics:
├─ Update Adoption (%)
│  └─ % of users on latest version
├─ Crash Rate (per 1000 launches)
│  └─ Alert if > 5% increase vs baseline
├─ Rollback Rate (%)
│  └─ % of updates triggering A/B rollback
├─ Download Success (%)
│  └─ % of manifests downloaded successfully
└─ Signature Verification (%)
   └─ % of manifest signatures that pass
```

Example Prometheus queries:
```promql
# Adoption rate (95th percentile)
histogram_quantile(0.95, rate(carbon_update_version_count[1h]))

# Crash rate trend
rate(carbon_crash_count[1h])

# Rollback triggers
increase(carbon_rollback_triggered[1h])
```

---

## Production Readiness Checklist

Before first release:

**Security**
- [ ] Certificate stored securely (never commit to git)
- [ ] Apple ID uses app-specific password (not full iCloud password)
- [ ] S3 bucket has versioning enabled
- [ ] IAM user has minimal S3 permissions

**Testing**
- [ ] Workflow tested locally with `--dry-run`
- [ ] Code signing verified on each platform
- [ ] Manifest signature verification passes
- [ ] S3 upload tested with real credentials

**Monitoring**
- [ ] Metrics dashboard created (Prometheus/Grafana)
- [ ] Slack alerts configured
- [ ] Runbooks written for emergency rollback
- [ ] On-call rotation updated

**Docs & Training**
- [ ] Team read GITHUB_SETUP.md
- [ ] Support team trained on version management
- [ ] Documentation updated for end users
- [ ] Legal review completed

---

## File Organization

```
carbon-native/
├── .github/
│   └── workflows/
│       └── release.yml                 ← Main GitHub Actions workflow
│
├── scripts/ci/
│   ├── release-pipeline.sh             ← Orchestration (bash)
│   ├── release-pipeline.ps1            ← Orchestration (powershell)
│   ├── sign-windows.ps1                ← Authenticode signing
│   ├── sign-macos.sh                   ← Gatekeeper + Notarization
│   └── notarize-poll.sh                ← macOS polling only
│
├── GITHUB_SETUP.md                     ← Detailed setup guide
├── GITHUB_ACTIONS_COMPLETE.md          ← This file
├── WORKFLOW_QUICK_START.md             ← Quick reference
├── LOCAL_TESTING_GUIDE.md              ← Testing before going live
└── CI_CD_INTEGRATION.md                ← Overall CI/CD documentation
```

---

## First Release Checklist

1. **Configure GitHub Secrets** (see `GITHUB_SETUP.md`)
   ```
   CARBON_CERT_PATH, CARBON_CERT_PASSWORD
   CARBON_DEVELOPER_ID, CARBON_APPLE_ID, CARBON_APP_PASSWORD, CARBON_TEAM_ID
   AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY
   ```

2. **Test Locally** (see `LOCAL_TESTING_GUIDE.md`)
   ```bash
   ./scripts/ci/release-pipeline.sh --version 0.1.0 --channel stable --dry-run
   ```

3. **Create Release Tag**
   ```bash
   git tag -a v0.1.0 -m "Initial release"
   git push origin v0.1.0
   ```

4. **Monitor Workflow**
   - GitHub Actions tab: https://github.com/your-org/carbon-native/actions
   - Watch for any failures
   - Expected time: 15-30 minutes (depending on notarization)

5. **Verify Release**
   - Check GitHub Releases page for assets
   - Check S3 bucket for uploaded binaries
   - Verify manifest signature: `bun run carbon signer verify manifest.json`

6. **Monitor Canary (24h)**
   - Check adoption: `bun run carbon publish status --channel stable`
   - Watch crash rates in telemetry dashboard
   - Be ready to yank if critical issues found

7. **Increase Rollout**
   - Day 2: Increase to 50%
   - Day 3: Increase to 100%

---

## Troubleshooting

### Workflow Fails on Windows Signing

```
Error: signtool not found
```

Solution: Ensure GitHub runner has Windows SDK. Add to workflow:
```yaml
- name: Install Windows SDK
  if: runner.os == 'Windows'
  run: |
    choco install windows-sdk-10.1
```

### macOS Notarization Times Out

```
Error: Notarization timed out after 600 seconds
```

Solution: Increase polling in `.github/workflows/release.yml`:
```yaml
# Change MAX_ATTEMPTS=120 (1h) to 240 (2h)
./scripts/ci/notarize-poll.sh dist/*.app
```

### S3 Upload Fails

```
Error: InvalidAccessKeyId
```

Solution: Verify IAM permissions and test locally:
```bash
aws s3 ls s3://carbon-releases/
aws s3 cp test.txt s3://carbon-releases/test.txt
```

---

## What's Next

✅ **Just Completed:**
- GitHub Actions workflow automation
- Secrets management guide
- Local testing guide
- Quick start reference

**Next Steps (manual):**
1. Configure GitHub Secrets
2. Test workflow with `--dry-run` locally
3. Create first release tag and push
4. Monitor the workflow execution
5. Verify staged rollout over 3 days

**Optional Enhancements:**
- Add Slack notifications (webhook URL in secrets)
- Implement metrics dashboard (Prometheus/Grafana)
- Create runbook for emergency procedures
- Add symbol server integration for crash dumps

---

**Ready to release! 🚀**

All infrastructure is in place. Next step: configure GitHub Secrets and create your first release tag.

See `WORKFLOW_QUICK_START.md` for the 3-command release process.
