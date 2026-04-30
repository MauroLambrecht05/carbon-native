# Phase 1 Baseline Measurements

Date: 2026-05-01

## Baseline Binary Size
- **carbon-mini.exe**: 6.02 MB (6,316,032 bytes)

## Breakdown (estimated from Cargo.toml analysis)
- wgpu (dx12 + wgsl): ~2.5 MB → extract to carbon-canvas plugin
- image decoders: ~0.8 MB → extract to carbon-image plugin  
- cpal + audio: ~0.4 MB → extract to carbon-audio plugin
- tokio + async: ~0.3 MB → evaluate removal
- tiny-skia: ~0.7 MB → stays in kernel
- rquickjs + QuickJS: ~0.7 MB → stays in kernel
- tao: ~0.4 MB → stays in kernel
- taffy: ~0.3 MB → stays in kernel
- fontdue + bundled font: ~0.2 MB → stays in kernel
- Other deps: ~0.4 MB

## Phase 1 Goals
1. Extract wgpu, image, audio to plugins
2. Evaluate tokio removal
3. Wire Tracy instrumentation
4. Implement damage tracking

## Target
- After extractions: 1.7–1.9 MB kernel
- With compiler opts: aim for <1.5 MB

## Status
Starting Phase 1 implementation.
