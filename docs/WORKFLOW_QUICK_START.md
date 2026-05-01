# Release Workflow Quick Start

Fast reference for common release operations.

## Release a New Version

```bash
# 1. Create and push a version tag
git tag -a v2.0.0 -m "Release 2.0.0"
git push origin v2.0.0

# GitHub Actions automatically starts the workflow
# Monitor at: https://github.com/your-org/carbon-native/actions
```

## Monitor Canary Rollout

```bash
# Check deployment status
bun run carbon publish status --channel stable

# If issues detected, roll back
bun run carbon publish yank v2.0.0 --channel stable --auto-rollback
```

## Increase Rollout

```bash
# Day 2: Move from 10% → 50%
bun run carbon publish rollout v2.0.0 --channel stable --percentage 50

# Day 3: Move from 50% → 100%
bun run carbon publish rollout v2.0.0 --channel stable --percentage 100
```

## Emergency Procedures

### If Critical Bug Found

```bash
# Yank version (prevents new installs)
bun run carbon publish yank v2.0.0 --channel stable --auto-rollback

# Users automatically downgrade to previous version
# Partition-based A/B rollback is automatic
```

### If Workflow Fails

1. Fix the issue locally
2. Increment the patch: `v2.0.1`
3. Push new tag: `git push origin v2.0.1`
4. Previous version stays available

---

## Secrets Configuration Checklist

Before first release, configure these in **Settings → Secrets and variables → Actions**:

- [ ] `CARBON_CERT_PATH` (base64-encoded .pfx)
- [ ] `CARBON_CERT_PASSWORD`
- [ ] `CARBON_DEVELOPER_ID` (macOS Team ID)
- [ ] `CARBON_APPLE_ID` (Apple email)
- [ ] `CARBON_APP_PASSWORD` (App-specific password)
- [ ] `CARBON_TEAM_ID` (10-char Apple Team ID)
- [ ] `AWS_ACCESS_KEY_ID`
- [ ] `AWS_SECRET_ACCESS_KEY`
- [ ] `SLACK_WEBHOOK` (optional)

---

## Workflow Structure

```
Release Tag (v2.0.0)
    ↓
[Build Matrix]  (parallel)
  ├─ Windows: cargo → NSIS → signtool
  ├─ macOS:   cargo → DMG  → codesign → notarize
  └─ Linux:   cargo → AppImage → gpg
    ↓
[Publish]
  ├─ Upload to S3/R2
  └─ Create GitHub Release
    ↓
[Canary Deploy]
  ├─ 10% rollout (24h monitoring)
  └─ Ready for 50% increase
```

---

## Tag Naming Convention

- **Stable**: `v2.0.0`, `v2.1.0`
- **Beta**: `v2.0.0-beta.1`, `v2.0.0-beta.2`
- **Alpha**: `v2.0.0-alpha.1`

Beta/Alpha tags are automatically marked as pre-releases on GitHub.

---

See `GITHUB_SETUP.md` for detailed configuration and troubleshooting.
