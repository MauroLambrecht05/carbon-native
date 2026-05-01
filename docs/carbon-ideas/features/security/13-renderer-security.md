# 13 - Renderer Security (Skia + GPU)

## What it is

Carbon renders through Skia. Skia is the Google-maintained 2D
graphics engine that powers Chrome, Android, Flutter, Firefox (in
parts). It includes parsers for raster images (PNG, JPEG, WebP,
GIF, AVIF), font formats (TrueType, OpenType, COLR/CPAL, CBDT),
SVG (in Skia's `module/svg`), path/PDF rendering, and a
GPU backend (Ganesh on GL/Vulkan/Metal, Graphite as the new
backend). Each parser is a security boundary that decodes
attacker-controlled bytes.

## Threat model

- **Image / font / SVG attacker**: a server (or local file) supplies
  a malformed image or font that exploits a parser bug. CVE history
  is long: libwebp BLASTPASS 2023, ImageMagick decade of CVEs,
  TrueType in countless engines, Skia's PDF subset.
- **GPU driver attacker**: shader or buffer state crafted to trigger
  a driver bug. Less common in user code but real (Pwn2Own 2022/2023
  on Intel and AMD drivers).
- **GPU side channel**: timing or memory aliasing across GPU
  contexts. Largely browser-class, less applicable to single-app
  Carbon, but worth tracking.

## Why it changes the landscape

Electron/Tauri inherit the platform's renderer. They do not isolate
the renderer process from the JS/main process beyond what the
underlying browser does. Carbon, with the option to run Skia in its
own process, can box image and font decode the way Chromium does.

## Implementation in Carbon

### Cap the parser surface

Disable codecs Carbon does not need:

- AVIF: ship libdav1d if needed; libavif's history is okay but
  there is no reason to enable everything.
- HEIC: same.
- PDF: do not link Skia's PDF backend. Carbon does not render PDF.
- SVG: Skia's SVG parser is not a security boundary by design. If
  Carbon needs SVG, parse it through a stricter validator (e.g.
  resvg) and rasterise to a Skia surface; never pass attacker SVG
  to Skia's parser.
- Tagged image variants (TIFF, BMP) - rarely needed; disable.

Enable only PNG, JPEG, WebP for raster, and TrueType / OpenType for
fonts.

### Bound the dimensions

Refuse images with width or height above a sane cap (e.g. 16384) or
total pixel count above (e.g. 64M pixels). Many parser bugs are
integer-overflow on dimension multiplication; the bound short-circuits
before the parser arrives at the bug.

Refuse fonts with > N glyphs (some bugs are in glyph table
iteration), composite fonts beyond a depth, or files larger than a
size cap (10 MB is generous).

### Sandbox image decode

Move all attacker-controlled decode into a tier-2 process (see
`02-sandbox-architecture.md`):

- A small child process whose only job is "give it bytes, get back a
  pixel buffer."
- Seccomp-bpf filter allowing only the syscalls needed (mmap, read,
  write, futex, exit). No fork. No exec. No network.
- IPC over the same MessagePack-framed protocol.
- Crash recovery: child crash = caller gets a "decode failed" error;
  host respawns the worker with a backoff.

Cost: a process boundary per decode batch. Mitigated by batching N
images per call. Still 5-20 us latency, fine for almost everything.

### Font parsing

Fonts are a particularly hot parser surface. Two options:

1. Use Skia's bundled HarfBuzz + FreeType, sandboxed in the decode
   process.
2. Parse with `ttf-parser` and `rustybuzz` in Rust, draw with Skia
   only after Rust has produced bounded glyph outlines.

Option 2 is more secure (memory-safe parser) and slightly slower.
For a security-first framework, prefer it.

### GPU process

Run the GPU backend in its own process when supported:

- macOS: GPU process via Metal; Apple already has the model in
  Chromium's macOS port.
- Windows: GPU process with restricted token; D3D12 commands cross
  the boundary.
- Linux: harder because Vulkan + DRM/KMS drivers can be tricky to
  proxy. Useful, not always practical.

When out-of-process: pixel buffers are shared via shared memory
handles passed by the host; commands are serialised; the GPU
process renders and signals.

### Shader validation

If Carbon ever exposes user/plugin-controlled shaders (it should
not, by default - draw blocks compile to op lists, not shaders),
validate the SkSL through Skia's compiler with reflection-only
mode and refuse to ship binaries containing user-uploaded shader
strings.

Limit shader runtime - GPU programs that loop too long are a DoS;
use occlusion timestamps and a watchdog to abort.

### draw block compilation

The DSL's `draw` block compiles to a flat op-list at build time,
not a string at runtime. This is by construction the right shape -
the runtime never sees attacker-built draw commands. Ensure the
compiled op-list passes through a verifier (bounded primitive
counts, no unsafe ops) at build time.

### Color management

Color profiles in images (ICC) have their own parser history. Skia
parses ICC; either disable ICC handling for untrusted inputs or
bound the parsed profile size.

### EXIF / metadata

Image metadata parsers are CVE factories. Strip metadata before
display unless a capability explicitly grants metadata access.

### Caching

Decoded image cache: bound size, evict, never share across realms
without a re-derivation. A cache key collision could be an
exploitable vector if the cache returned the wrong pixel data.

### Vulkan / Metal / D3D12 specifics

Modern GPU APIs allow tighter control than OpenGL:

- Validation layers in debug builds catch driver UB; do not ship
  them in release but use them in CI.
- Bind only the buffers a draw needs; do not leave persistent bind
  slots that previous frames populated.
- Avoid GPU-side `printf` extensions in production.

### Headless fallback

If the GPU process crashes or the driver is broken, fall back to
software rendering (Skia's CPU backend). Slower but a known-good
path; treat it as the safe default for the GPU-attacker tier.

## Costs

- Sandbox decode: per-decode IPC overhead; batch.
- GPU process: shared-memory plumbing; minor latency.
- Memory-safe font parser (option 2): 10-20% slower than
  HarfBuzz+FreeType; rarely the bottleneck.
- Cap dimensions: occasional rejected legitimate input; document.

## Failure modes

- A driver bug that escapes through validated commands. Mitigation:
  GPU process boundary; the host process is unaffected by the GPU
  process crashing.
- A parser bug in a codec Carbon kept enabled. Mitigation: continuous
  fuzzing; pin Skia to recently-patched versions.
- A font with a malformed table that bypasses ttf-parser's checks.
  Mitigation: fuzz ttf-parser as well (it is upstream-fuzzed already).
- The decode worker process itself is compromised. Mitigation: it
  has only the seccomp-allowed syscalls; even RCE there cannot do
  much beyond return malicious pixels.

## Prior art

- *Chromium's renderer + GPU + utility process model* - the gold
  standard. The "image decoder service" inside utility is exactly
  what Carbon's tier-2 decode worker should be.
- *libwebp CVE-2023-4863 (BLASTPASS)* - ImageIO call path, weeks of
  cross-vendor patching. Cited reason for sandboxing image decoders.
- *FreeType / HarfBuzz CVE history* - hundreds of font-parser CVEs
  over a decade.
- *Skia's own CVE history* - regularly patched; pin against
  upstream.
- *ttf-parser, rustybuzz, ab-glyph* - memory-safe Rust font tooling.
- *vello / piet* - Rust 2D renderers; not yet at Skia parity but
  improving.
- *GPU sandbox in Chromium / WebKit* - production reference.
- *NSO Pegasus exploit chain* (2021, 2023) - heavy use of media
  parsers as the entry point. Don't be the next target.

## Concrete recommendations

1. Disable every Skia codec Carbon does not actively render; whitelist
   PNG, JPEG, WebP, TTF/OTF only.
2. Decode images in a tier-2 sandboxed worker process; never decode
   in the host.
3. Use a memory-safe font parser (`ttf-parser` + `rustybuzz`) over
   HarfBuzz+FreeType; pay the slight perf cost.
4. Cap dimensions and file sizes for every codec input.
5. GPU process where the platform supports it; software-render
   fallback if unavailable.
