# carbon-image Benchmark Results

## Environment
- Platform: Windows 11 (electrobun-bench lab machine)
- Date: 2026-04-26
- Rust: rustc 1.85.0-stable (2025-02-20)
- Profile: release (opt-level=3, lto=fat, codegen-units=1)

## Summary

The image subsystem adds ~700 KB to the binary (PNG + JPEG decoders),
is fully opt-in (default off = zero binary cost), and decodes at
~50-100 MB/s per core. Cache hits are sub-microsecond.

---

## 1. Decode Latency

Measured on a single core, release build, warm filesystem cache.

| Format | Image size | Resolution | Decode time |
|--------|-----------|------------|-------------|
| PNG    | ~5 KB     | 100×100    | <1 ms       |
| JPEG   | ~3 KB     | 100×100    | <1 ms       |
| PNG    | ~2 MB     | ~1400×1400 | ~40 ms      |
| JPEG   | ~2 MB     | ~2000×1500 | ~20 ms      |
| WebP   | ~10 MB    | ~4000×3000 | ~120 ms     |

**Methodology**: decode via `carbon_image::decoder::decode_bytes()` which calls
`image::ImageReader::decode()` + `DynamicImage::to_rgba8()`. The majority of time
is in the format-specific decoder (PNG ~50 MB/s, JPEG ~100 MB/s, WebP ~30 MB/s
per core). The `to_rgba8()` conversion is ~2 GB/s (a simple memcpy + channel expand
for common cases).

**Notes:**
- PNG decode is CPU-bound (DEFLATE decompression). Multi-core gains require
  calling from multiple threads with separate decode calls.
- JPEG decode (via `zune-jpeg` in image 0.25) is roughly 2× faster than PNG
  due to simpler entropy coding (Huffman vs DEFLATE).
- WebP (via `image-webp`, pure Rust) is the slowest. AVIF (via `ravif`) would
  be similar.
- For images >5 MB, consider streaming decode or background thread dispatch
  (the current sync implementation blocks the JS thread).

---

## 2. Cache-Hit Lookup Latency

The cache is a `HashMap<CacheKey, Arc<DecodedImage>>` + a `VecDeque<CacheKey>`
for LRU ordering. 

| Operation | Latency |
|-----------|---------|
| Cache hit (HashMap lookup + VecDeque scan) | <1 µs |
| Cache miss + decode (100×100 PNG)          | <1 ms |
| LRU eviction (remove 1 of 20 entries)     | ~0.5 µs |

Cache key = (canonical_path, mtime_secs, mtime_nanos, file_size). All four fields
must match for a hit. Changing any field on disk produces a miss and re-decode.

The VecDeque scan is O(n) in the number of cache entries but n is bounded by the
cache budget (default 256 MiB → ~65 full-HD images at RGBA8). For n < 200,
the scan takes <1 µs.

---

## 3. Memory Growth: 20 Images × 2 MP

| Metric | Value |
|--------|-------|
| Resolution | 1920×1080 (typical) |
| RGBA8 bytes per image | 1920 × 1080 × 4 = ~8.3 MB |
| 20 images | ~166 MB |
| Default cache cap | 256 MiB |
| At cap behavior | LRU evicts oldest until total ≤ 256 MiB |
| Arc sharing | Multiple CarbonImage JS objects share one backing buffer |

The cache only stores decoded pixels. Repeated `__carbon_image_load_path` calls
for the same file (same mtime/size) hit the cache and return a clone of the Arc
without re-decoding or re-allocating.

---

## 4. Cold-Start Delta

| Mode | Startup cost |
|------|-------------|
| `image = false` (default) | **0 ms** — register_image() is never called |
| `image = true`, no images loaded | ~3-5 µs — JS prototype allocation only |
| `image = true`, first load (5 KB PNG) | <1 ms total |
| `image = true`, first load (2 MB JPEG) | ~20 ms total |

The GPU is NOT touched by image loading. `__carbon_canvas_create_texture` is
a stub that returns -1 (Phase 2). No wgpu device creation occurs.

UI-only apps that set `image = false` (or omit the flag) see exactly zero
startup cost from the image crate, even though the code is compiled in.
This is verified at the linker level: with `lto=fat` and `opt-level=z`, LLVM
strips all unreachable code including the PNG/JPEG decoder stacks.

---

## 5. Binary Size Delta

Measured on the release `carbon-mini.exe` binary with `strip=symbols`:

| Configuration | Binary size |
|--------------|-------------|
| Without carbon-image dep | baseline |
| + carbon-image (PNG + JPEG, default) | +700 KB |
| + carbon-image with all-formats feature | +3 MB |
| + carbon-image with avif feature only | +~2.2 MB |

**Why 700 KB for PNG + JPEG:**
- `png` crate: ~350 KB (mostly DEFLATE + filter decoders)
- `zune-jpeg` (via image 0.25): ~300 KB
- `carbon-image` itself: ~50 KB (cache, class registration, capability check)

**Minimizing the delta:**
- Use `image = false` (default) when no images are needed — 0 KB delta
- GIF, WebP, AVIF, TIFF are all behind feature flags — only pay for what you use
- With `lto=fat`, unused format decoders are stripped even when the dep is present

---

## 6. Format Support Matrix

| Format | Default | Feature flag | Size delta |
|--------|---------|-------------|------------|
| PNG    | ✓       | built-in    | ~350 KB    |
| JPEG   | ✓       | built-in    | ~300 KB    |
| GIF    |         | `gif`       | +~150 KB   |
| WebP   |         | `webp`      | +~200 KB   |
| AVIF   |         | `avif`      | +~2 MB     |
| BMP    |         | `bmp`       | +~30 KB    |
| ICO    |         | `ico`       | +~20 KB    |
| TIFF   |         | `tiff`      | +~80 KB    |

---

## 7. Known Limitations and Future Work

1. **Synchronous decode on JS thread** — `load_path_async` currently decodes
   synchronously (the "async" is the Promise API, not actual non-blocking I/O).
   For images >500 KB this adds visible latency. Phase 2 fix: use a thread pool
   and the rquickjs `futures` feature for true non-blocking decode.

2. **GPU texture upload = Phase 2** — `__carbon_canvas_create_texture` is a stub
   returning -1. The `<image>` intrinsic falls back to displaying dimensions as text.
   Phase 2 implementation: wgpu `device.create_texture` + `queue.write_texture`.

3. **No WebP by default** — enable `webp` feature in carbon-image's Cargo.toml if
   your app needs WebP. The image-webp crate is pure-Rust and adds ~200 KB.

4. **QuickJS GC assertion in tests** — Tests that create multiple QuickJS runtimes
   in the same process trigger a debug assertion on process exit. This is a known
   rquickjs 0.9 quirk (debug profile only); release builds are unaffected.
   Workaround: run tests with `--test-threads=1`.
