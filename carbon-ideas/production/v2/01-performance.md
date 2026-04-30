# Performance & Build/Deploy

Covers items 1 and 10 from the v2 brief. v1 set up architecture; v2 cashes the cheques.

## 1.1 Compile-time scene-graph flattening

**Goal.** A static `draw` block becomes a single op-list constant at build time, not a tree of function calls reconstructed every frame.

**What ships.**
- New Babel pass after `draw-block.ts`: literal-folds `rect`, `circle`, `path`, `text` calls whose arguments are constant or depend only on signal reads, into a pre-encoded `DrawList` blob held as a module-level `Uint8Array`.
- Reactive sub-regions are extracted as "patch points" — offsets into the blob with a typed updater. Frame work becomes "memcpy the constant blob, write 12 bytes for the dirty patch points."
- Spec extension to `08-draw-blocks.md`: every `draw` block emits both a fast path (flattened) and a fallback (current op-list builder) for cases the analyser rejects.

**Why now (not v1).** v1 needed the runtime op-list builder to exist before it could be skipped. The flat path is a pure compile-time optimisation over the v1 wire format.

**Risks.** Analyser false negatives (silently slow). Mitigation: `carbon doctor --perf` reports per-`draw`-block whether the fast path engaged.

**Effort.** M.

## 1.2 IPC call batching at the Babel level

**Goal.** Two adjacent `native fn` calls in the same statement-group cost one round-trip, not two.

**What ships.**
- A new visitor `batch-region.ts` that, inside an `await`-free expression sequence reading no JS state between calls, rewrites `[a(), b(), c()]` into one batched envelope.
- Wire-format addition: `BatchedCall` envelope (already specced in IPC schema as a future field; v2 lights it up).
- Engine side: each plugin's command dispatcher accepts a vector of calls and returns a vector of replies. Order preserved.
- Backpressure: batches cap at 64 calls; oversize batches split.

**Why now.** Process-isolated plugins make round-trips the dominant cost. v1's <500µs p99 floor is a per-call ceiling; batching makes it a per-burst ceiling.

**Risks.** Reordering hazards if the analyser misjudges side effects. Mitigation: the visitor only batches calls to commands declared `pure = true` or `read-only = true` in `plugin.toml`.

**Effort.** M.

## 1.3 Layout-aware reactivity

**Goal.** A signal that only affects layout never schedules a paint; a signal that only affects paint never schedules layout.

**What ships.**
- Char's effect graph gains a phase tag (`Layout`, `Paint`, `Compose`). Effects are dispatched by phase per frame.
- The Taffy bridge declares which signals it consumed during layout; the scheduler uses that set to skip paint when only non-layout signals change, and skips layout when paint-only signals change.
- New `effect.layout(...)` and `effect.paint(...)` constructors in Char. The DSL's `effect` lifecycle scopes (item 2) target these.
- Frame budget metric: per phase, exposed in devtools.

**Why now.** v1 framework README explicitly named this as deferred. The Char scheduler exists; v2 wires phase awareness through it.

**Risks.** Mis-tagged effects cause stale layout/paint. Mitigation: dev mode runs every effect in both phases for the first 100 frames and warns on divergence.

**Effort.** L.

## 1.4 GPU-direct draw caching

**Goal.** A static surface (icon, glyph atlas slice, decorative rect-set) renders to a GPU texture once and is composited thereafter.

**What ships.**
- `draw cached F(...)` modifier on `draw` blocks, lowering to an `SkPicture` recorded once and replayed via `drawPicture`.
- Cache key = hash of the flattened op-list + uniforms. Eviction LRU, configurable budget (default 64 MB GPU).
- Char auto-promotes `draw` blocks read inside a memo whose dependencies haven't changed for N frames (default 30). Opt-out via `draw uncached`.

**Why now.** Compile-time flattening (1.1) gives us a stable hashable op-list. Without 1.1, the cache key would churn.

**Risks.** GPU memory pressure on integrated GPUs. Mitigation: budget is a fraction of reported VRAM, not absolute.

**Effort.** M.

## 1.5 AOT-compiled JS

**Goal.** Cold start drops because the engine reads bytecode, not parses JS.

**What ships.**
- `carbon build` produces a serialised V8 startup snapshot (`app.snapshot`) of the JS bundle: parsed, top-level executed, ready to call into. The engine memory-maps it on launch.
- Snapshot includes the Char runtime, the user's component definitions, and the DSL runtime helpers. Plugin-loaded JS stays parsed at runtime.
- Fallback: `--no-snapshot` for dev. Snapshot is a build-time artifact only.

**Why now.** v1 ships esbuild output (parsed at runtime). The snapshot pipeline assumes a stable runtime API surface, which v1 stabilises.

**Risks.** Snapshots are V8-version-locked. Mitigation: the engine carries the V8 version in its ABI metadata; cross-version snapshots regenerate at install.

**Effort.** L.

## 1.6 Startup time deltas (target table)

| Metric | v1 floor | v2 target |
|---|---|---|
| Cold start to first window visible | <300 ms | <120 ms |
| First paint | <500 ms | <200 ms |
| Idle memory after first paint | <80 MB | <55 MB |
| Per-call FFI latency p99 (process-isolated) | <500µs | <250µs unbatched, <80µs/call in batches |
| Reactive update → first frame p99 | <16 ms | <8 ms |
| HMR roundtrip (dev) | <500 ms | <150 ms |

CI guards every cell. Regressions >10% block the PR.

**Effort.** Cross-cutting; sized inside each item above.

## 1.7 Memory baseline drop

**Goal.** A blank Carbon window costs less than 50 MB RSS.

**What ships.**
- Engine compiled with `panic=abort`, LTO, `opt-level="z"` for release.
- Skia built with selective backends (Vulkan on Linux/Win, Metal on mac); GL fallback only when probing.
- Char drops the universal-renderer compatibility shims that v1 retained.
- One arena per window for transient per-frame allocations; freed wholesale after commit.

**Effort.** M.

## 10.1 AOT-compiled bundle as engine input

(Same as 1.5 — the bytecode path is *both* a perf win and a deploy mechanism.)

The deploy angle: `app.snapshot` is content-addressed (sha256 in the filename). The engine resolves snapshots by hash, so two apps that share a Char runtime version share that page in the snapshot region of the engine's startup.

## 10.2 Signed delta updates

**Goal.** A 30 KB string change ships a 30 KB update, not a 5 MB installer.

**What ships.**
- `carbon publish app` produces both a full bundle and a binary diff against the previous N (default 5) releases. Diffs use `bsdiff` or `zstd --long --patch-from`.
- `latest.json` lists per-version diffs with sha256 + ed25519 signature.
- The updater plugin (already shipped in v1 as `@carbon/plugin-updater`) gains a `prefer-delta` mode: it picks the smallest valid path from current → latest, falling back to full bundle.
- Engine binary itself updates via the same mechanism; engines and apps are versioned independently.

**Why now.** v1 ships full-archive replacement. The cryptographic floor (ed25519, manifest format) is in place; v2 layers diffs over it without breaking the v1 client.

**Risks.** Patch chains compound corruption. Mitigation: every patch result re-validates against the target sha256 before swap.

**Effort.** M.

## 10.3 Content-addressed CDN for assets

**Goal.** Asset paths in a deployed bundle are immutable hashes; CDNs cache forever.

**What ships.**
- The `asset()` DSL call already content-hashes at build (v1). v2 makes the hash the URL: `/assets/sha256-<hex>.<ext>`.
- `carbon publish app --assets-cdn=https://cdn.example.com` uploads only new hashes (skip-existing) and rewrites the bundle's asset table.
- The engine's asset loader transparently resolves http(s):// asset handles with on-disk LRU cache keyed by hash.
- Offline-first: bundled assets stay embedded; CDN is a fallback for assets that change post-release (theme packs, locale strings).

**Why now.** Hashing is v1; serving from a CDN with hash-stable URLs is the next derivative.

**Risks.** First-launch network dependency if assets are CDN-only. Mitigation: build emits a manifest of "must-be-local" assets that the bundler embeds unconditionally.

**Effort.** S for the CDN protocol; M including the LRU and the upload tool.
