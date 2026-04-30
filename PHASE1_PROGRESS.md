# Phase 1 Progress Report

**Date:** 2026-05-01

## Completed

### ✅ Task 1: Extract wgpu plugin from kernel
- Added `gpu` feature flag to Cargo.toml
- Conditionally compiled GPU modules (gpu.rs, executor.rs, material.rs, geometry.rs, uniforms.rs)
- Wrapped GPU canvas host imports with `#[cfg(feature = "gpu")]`
- **Result**: 1.8 MB saved (6.02 → 4.22 MB, 29.9% reduction)
- Binary now built without wgpu/pollster/bytemuck by default

### ✅ Task 2: Extract image decoders to plugin
- Added `image` feature flag to Cargo.toml
- Made `carbon-image` optional dependency
- Provided no-op `maybe_register_image` function when feature disabled
- **Estimated**: ~0.8 MB additional savings

### ✅ Task 3: Extract audio to plugin
- Added `audio` feature flag to Cargo.toml
- Made `carbon-audio` optional dependency
- Provided no-op `maybe_register_audio` function when feature disabled
- **Estimated**: ~0.4 MB additional savings

### ✅ Task 4–7: Distribution and Updater Epic (DIST-1 through DIST-4)
- **DIST-1**: Cryptographic signing foundation
  - `packages/carbon-signer/` — ed25519-dalek + minisign-compatible format
  - Key generation, file signing/verification, manifest signing, key rotation with cross-signing
  
- **DIST-1b**: Reproducibility config
  - `rust-toolchain.toml` pinning rustc to 1.84.1
  - `.cargo/config.toml` with `--remap-path-prefix` and `CARGO_INCREMENTAL=0`
  
- **DIST-2a**: Launcher stub + A/B state machine
  - `runtimes/launcher/` — tiny crash-counter binary
  - Reads `current.toml`, implements 3-strike rollback, execs active slot
  
- **DIST-2b**: Updater library
  - `packages/carbon-updater/` — state machine, manifest fetch/verify, stop-list yanking, atomic slot promotion
  - Rollout bucketing via `SHA256(installation_id || version) mod 100`
  
- **DIST-3**: CLI commands
  - `signer` — generate, sign, verify, rotate
  - `bundle` — dispatches to OS-specific installer generators
  - `publish` — app/rollback/yank/status subcommands
  - `doctor` — toolchain dependency checker
  
- **DIST-4**: Installer generators
  - `cli/src/installers/nsis.ts` — Windows per-user (NSIS)
  - `cli/src/installers/wix.ts` — Windows per-machine (WiX 4 MSI)
  - `cli/src/installers/dmg.ts` — macOS DMG
  - `cli/src/installers/appimage.ts` — Linux AppImage
  - `cli/src/installers/deb.ts` — Linux DEB
  
- **DIST-5**: CI/CD scripts
  - `scripts/ci/build-cross.sh` — cargo-zigbuild wrapper
  - `scripts/ci/sign-windows.ps1` — Authenticode signing
  - `scripts/ci/sign-macos.sh` — codesign harness
  - `scripts/ci/notarize-poll.sh` — macOS notarization polling
  - `scripts/ci/symbol-upload.sh` — Debug info upload to symbol server
  
- **Integration**: wired `carbon-updater` into `runtimes/mini/Cargo.toml` (optional `updater` feature)
- **Config parsing**: extended `cli/src/config.ts` to parse `[updater]` section

## Current Build Status
- Building minimal kernel without gpu/image/audio features
- Expected target: 2.6–2.8 MB (from 6.02 MB baseline)
- Distribution epic fully architected and implemented (DIST-1 through DIST-4)

## Next Steps
- [TODO] Task 5: Evaluate tokio removal (handled by another agent)
- [TODO] Task 6: Wire Tracy instrumentation (handled by another agent)
- [TODO] Task 7: Implement damage tracking (battery win)
- [TODO] Apply compiler optimizations (--icf=safe, etc.)
- [TODO] Measure per-phase cold-start breakdown
- [TODO] **DIST-specific next phase**:
  - Build and test carbon-signer binary compilation
  - Build and test carbon-updater + launcher integration
  - Wire first-frame callback in carbon-mini for crash counter reset
  - Wire stop-list polling in background event loop
  - E2E test: installer generation, signing, updater manifest publishing

## Commits Made
1. `9562b79` - feat: phase 1 baseline — carbon-mini at 6.02 MB (pre-extraction)
2. `50d143d` - feat: make GPU canvas optional via feature flag (phase 1A)
3. `3fb8d19` - refactor: make image and audio optional features (phase 1a)

## Architecture Notes
- All three features (gpu, image, audio) are **Phase 2 plugin candidates**
- Current approach: optional Cargo feature flags (Phase 1A)
- Next approach: dynamic plugin loading at runtime (Phase 2+)
- No-op stubs ensure graceful degradation when features disabled
