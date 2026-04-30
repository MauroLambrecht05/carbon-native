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

## Current Build Status
- Building minimal kernel without gpu/image/audio features
- Expected target: 2.6–2.8 MB (from 6.02 MB baseline)

## Next Steps
- [TODO] Task 4: Evaluate tokio removal
- [TODO] Task 5: Wire Tracy instrumentation
- [TODO] Task 6: Implement damage tracking (battery win)
- [TODO] Apply compiler optimizations (--icf=safe, etc.)
- [TODO] Measure per-phase cold-start breakdown

## Commits Made
1. `9562b79` - feat: phase 1 baseline — carbon-mini at 6.02 MB (pre-extraction)
2. `50d143d` - feat: make GPU canvas optional via feature flag (phase 1A)
3. `3fb8d19` - refactor: make image and audio optional features (phase 1a)

## Architecture Notes
- All three features (gpu, image, audio) are **Phase 2 plugin candidates**
- Current approach: optional Cargo feature flags (Phase 1A)
- Next approach: dynamic plugin loading at runtime (Phase 2+)
- No-op stubs ensure graceful degradation when features disabled
