# Devtools v2

v1 ships logs, metrics, and traces (per polish checklist). v2 makes the devtools a tool you use *while* developing, not just a port to scrape.

## 6.1 Time-travel debugger

**Goal.** Step backwards through reactive updates, see which signal fired, replay from any point.

**What ships.**
- Char's scheduler logs every commit (signal write → derive → effect → layout → paint) into a circular buffer (default 5000 commits, ~20 MB).
- The devtools UI shows a timeline; clicking a frame restores the JS state to that point and re-renders.
- Restoration uses immer-style structural sharing: signals are versioned, not deep-copied; a "set to commit N" walks the version chain.
- Plugin calls in the buffer are recorded with their arg/reply payloads; replay re-issues idempotent calls (read-only) and stubs non-idempotent ones (write).

**Why now.** Char's scheduler is centralised in v2 (post-1.3). v1's scheduler is too distributed for a single recording point.

**Risks.** Memory cost. Mitigation: the buffer is ring-bounded; `--record-all` is opt-in for crash repro sessions.

**Effort.** L.

## 6.2 Scene-graph diff over time

**Goal.** "What changed in the scene graph between frame N and frame N+1?" answered as a structured diff.

**What ships.**
- Every commit emits a structural diff against the previous scene tree (insertions, removals, prop changes, layout-box deltas).
- Diff stored in the same circular buffer as 6.1.
- UI: split-tree view, side-by-side; per-node "first changed at frame X" annotations; "show only changed" filter.
- Diff format is shareable: `carbon trace export frame=1234 > frame.cjson` produces a serialised diff for bug reports.

**Why now.** Compile-time scene flattening (1.1) makes the tree shape stable enough for a meaningful diff.

**Risks.** Diff volume on a busy frame. Mitigation: per-node coalescing (multiple writes to one prop in one commit collapse to last write).

**Effort.** M.

## 6.3 Reactive replay of recorded sessions

**Goal.** A user reports a bug; they upload a recording; the developer replays it locally and steps through.

**What ships.**
- `carbon record` flag on dev/prod builds. With user consent, captures inputs (clicks, keystrokes, plugin replies) and signal writes into a `.carbontrace` file.
- `carbon trace replay session.carbontrace` opens the app in a deterministic mode: real time is mocked, plugin calls are served from the recording.
- Useful for: reproducing race conditions, regression testing, fuzzed input replay.
- Privacy: PII filter (paths under home, env vars, file contents) applied at record time; user opts in per session.

**Why now.** Time travel (6.1) provides the in-engine machinery; the recording format is a serialised tail of the same buffer.

**Risks.** Non-determinism creeps in (timestamps, RNG, network). Mitigation: `Math.random` and `Date.now` are intercepted in record/replay mode; network goes through the recording.

**Effort.** L.

## 6.4 Remote inspection over SSH for shipped builds

**Goal.** A production app on a customer's machine is debuggable without shipping a new build.

**What ships.**
- The engine includes a CDP-shaped (Chrome DevTools Protocol) endpoint, *off by default*. An admin enables it via a signed token (so end users can't be tricked into enabling it).
- Token grants access scoped to a debug capability (read scene graph, read traces). Mutation requires a second signed scope.
- Transport: WebSocket on a unix-domain or named-pipe socket that the developer SSH-tunnels to. Never on a TCP port by default.
- Tooling: VS Code's CDP debugger Just Works against the tunnel; Chrome DevTools front-end attaches.

**Why now.** Prior items (3.5, 6.1) need CDP shaping; this is the user-facing application.

**Risks.** Misconfigured tokens leak debug surface. Mitigation: tokens are user-bound, expire by default in 1 hour; engine refuses connections without a fresh token.

**Effort.** M.

## 6.5 GPU memory + frame budget integration

**Goal.** A frame slip is attributed to "the asset cache evicted glyph X" or "JS effect Y took 4 ms," not "something overshot 16 ms."

**What ships.**
- Per-frame metrics: CPU time per phase (layout, paint, JS), GPU time per draw call (via Vulkan/Metal/D3D12 timestamp queries), GPU memory in use (textures, buffers, draw caches).
- The flamechart UI overlays the frame budget; phases over budget glow red.
- Frame metadata: which signals fired, which effects ran, which `draw` blocks rebuilt vs cached (item 1.4).
- Export: `carbon bench frame=N` writes a per-frame artefact for CI regression.

**Why now.** With caching (1.4) and phased reactivity (1.3), v2 has both the data sources and the consumers.

**Risks.** Timestamp queries cost on integrated GPUs. Mitigation: enabled only in dev mode by default; production builds need `--profile` flag.

**Effort.** M.

## 6.6 Devtools v2 surface summary

| Tool | Backed by | Primary user |
|---|---|---|
| Time-travel | Char scheduler buffer | App author debugging reactivity |
| Scene-graph diff | Per-commit diff stream | Author hunting visual regression |
| Reactive replay | Recorded session files | Bug triage |
| Remote SSH inspection | CDP-shaped engine endpoint | Production support |
| GPU + frame budget | Skia/wgpu timestamp queries | Performance tuning |
| FFI source maps (3.5) | DWARF + JS source maps | Cross-language debugging |
