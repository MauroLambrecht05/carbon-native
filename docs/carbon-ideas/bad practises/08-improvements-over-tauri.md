# 08 — Concrete Improvements Over Tauri

The previous seven files are about traps. This one is positive: the deltas worth building, in priority order. Each item references the trap it answers and the existing project doc that motivates it.

---

## 1. Zero-copy binary IPC as the default

**Trap answered:** `02 §1` (JSON for everything).
**Tauri baseline:** `Response::new(bytes)` exists but is opt-in; the docs lead with JSON.

**Delta:**
- The codegen for `#[command]` looks at the return type. `Vec<u8>`, `Bytes`, `&[u8]` → binary path automatically. `T: Serialize` non-byte → schema-driven binary (Cap'n Proto / postcard) by default; JSON only on explicit `#[serde]` annotation.
- The TS client gets `Promise<ArrayBuffer>` or `Promise<T>` (typed via codegen) — never `Promise<any>`.
- Benchmark: 1 kHz `invoke` of a 4 KB payload should be <1 ms p99 round-trip on a 2020 laptop. Tauri JSON path is ~3–5 ms today.

**Cost:** more codegen complexity. Worth it.

---

## 2. Skia by default, WebView opt-in

**Trap answered:** `03 §1` (WebView default).
**Tauri baseline:** WebView is the only path.
**Existing doc:** `findings/02-skia-frontend-unified-architecture.md` already lays out the architectural shape.

**Delta:**
- `Window::new()` defaults to a Skia-rendered surface with a layout/style/paint pipeline (taffy + a small CSS-token system + Skia's display list).
- `Window::with_webview()` is the explicit opt-in for a WebView path (e.g. embedding a 3rd-party HTML editor).
- Both surfaces share the IPC bus, the capability system, and the bundle pipeline. Only the UI layer differs.

**Cost:** the multi-year work in `03 §12`. Worth it iff "consistent UI everywhere" is a top-3 product priority.

---

## 3. Capability codegen, not capability authoring

**Trap answered:** `02 §5` and `07 §2` (capability sprawl).
**Tauri baseline:** capabilities are hand-authored TOML/JSON files; the matching is string-based.

**Delta:**
- A capability is a property of the `#[command]` declaration, not a separate file:
  ```rust
  #[command(capability = "fs.read", scope = "$APP_DATA/**")]
  fn read_app_data(path: VirtualPath) -> Result<Bytes, AppError> { ... }
  ```
- The CLI generates the capabilities manifest from the command set.
- The renderer-side TS client offers only commands the window's capability set authorises; misuse is a TS error.
- A `cap audit` command shows the generated tree and what's reachable from each window.

**Cost:** more invasive proc macros. Pays back at every release as the capability surface stops drifting.

---

## 4. Hermetic cross-builds via `zig cc`

**Trap answered:** `06 §1, §2` (cross-build, toolchain download).
**Tauri baseline:** per-OS runners, native toolchains, online toolchain fetch.
**Existing doc:** `findings/01-runtime-optimization.md` §4.5.

**Delta:**
- `runtime build --target x86_64-pc-windows-msvc` from a Linux host produces a signed-ready `.exe` and a `.pdb`. Signing happens later on a Windows host.
- All toolchains are pinned by hash, vendored or pulled from a checksummed mirror.
- `runtime cache prefetch --all-targets` pre-stages everything for an offline build.
- `cargo-zigbuild` is the existence proof; package it as a first-class workflow.

**Cost:** native toolchains still needed for the *signing* step, not the *compile* step. Significantly reduces CI matrix complexity.

---

## 5. One-process Skia + WebView, with a documented multi-process upgrade path

**Trap answered:** `01 §2` (multi-process bolted on).

**Delta:**
- v1: single-process. All windows in-process. Documented limitation: a hung window hangs the app.
- v2: optional multi-process via a `RunMode::Sandboxed` flag. Same APIs; the runtime spawns a helper process per window when set.
- v3: untrusted plugins forced into the sandboxed mode.

The path is straight; the v1 single-process is honest about being single-process.

---

## 6. Built-in IPC tracer + perf budget

**Trap answered:** `02 §12` (no IPC inspection).

**Delta:**
- Always-on counters: invoke count per command, p50/p99 latency, payload size.
- Dev build: HUD overlay (a Skia overlay window) showing the live numbers.
- CI smoke test: every release runs a soak test that fires a known IPC pattern; flags regressions in p99 latency or memory.

**Cost:** ~10 KB of code, mostly in the dev path.

---

## 7. Built-in headless mode

**Trap answered:** `01 §12` (no headless story).

**Delta:**
- `runtime run --headless` paints to an offscreen surface, routes IPC over stdin/stdout JSON-RPC.
- Deterministic event injection: `{"type": "click", "x": 100, "y": 200}` from stdin gets converted into a real input event.
- Screenshot via `--screenshot path.png`.
- Playwright/Detox-equivalent automation, built once.

**Cost:** the offscreen surface plumbing is small if the renderer is Skia (Skia already supports offscreen). If the renderer is the OS WebView, this is harder.

---

## 8. Updater with rollback + transparency

**Trap answered:** `06 §9, §10` (one-way updater, weak verification).

**Delta:**
- A/B partition install layout: previous version stays on disk for one rollback.
- Sign the manifest with Ed25519; pubkey baked in.
- Stop-list: the runtime checks a signed remote endpoint on startup; if the current version is on the stop-list, refuses to start (or self-rolls-back).
- Append-only public log of release manifests; users can verify their version was published.

---

## 9. Permission system bound to OS permissions where they exist

**Trap answered:** `07 §17` (capabilities baked, never revoked).

**Delta:**
- macOS TCC integration: camera/mic/photos/contacts/location capabilities trigger the real TCC prompt; revocation in System Settings revokes for the runtime.
- Windows: similar via `appcapabilities` for MSIX.
- Linux: the OS doesn't have an equivalent for most permissions; the runtime falls back to a self-managed prompt with persistence.

**Cost:** per-OS native code; medium.

---

## 10. Type-safe accessibility tree, built from the same component declaration

**Trap answered:** `03 §4` (a11y retrofit).

**Delta:**
- The component DSL declares `role`, `label`, `description` alongside layout. The runtime emits both a render tree and an a11y tree from one source.
- `accesskit` plumbs to UIA / NSAccessibility / AT-SPI.
- CI test: every screen rendered through `accesskit-test` to verify the tree matches expectations.

**Cost:** discipline to declare a11y at component time, not at QA time.

---

## 11. Single-config plus split-where-it-helps

**Trap answered:** `01 §10` (manifest sprawl).

**Delta:**
- One `app.toml` for the app shell.
- `capabilities/` per window (because they're per-window — a real reason to split).
- Nothing else.
- A `runtime info` command that shows the merged effective config.

---

## 12. Stable C ABI for plugins / WIT for extensions

**Trap answered:** `06 §16` (plugin breakage).

**Delta:**
- Trusted plugins (built into the app at compile time): Rust-only, full source access, breakage allowed at major versions.
- Untrusted extensions (user-installed at runtime): WASM components with `wit` interfaces. ABI stability is the WIT contract, not the runtime's internal types.

Two tiers, two ABIs, no muddle.

---

## 13. Reproducible bundles by construction

**Trap answered:** `06 §12`.

**Delta:**
- All bundle steps are deterministic: pinned toolchain, `--remap-path-prefix`, `SOURCE_DATE_EPOCH`, sorted file lists, locked deps.
- A bundle hash is the same across two CI machines given the same git SHA.
- Symbol files (`.dSYM`, `.pdb`, split DWARF) auto-uploaded to a symbol server keyed by build ID.

**Cost:** mostly discipline. Pays back the first time a user reports a stack trace.

---

## 14. Real macOS responder-chain integration

**Trap answered:** `04 §3`.

**Delta:**
- The window class is an `NSWindow` subclass that participates in the responder chain.
- Default Edit/Window/App menus wired to first-responder selectors out of the box; Cmd+Q, Cmd+W, Cmd+, all work without app code.
- `tao` (Tauri's window crate) doesn't quite do this; we need a thin macOS-specific layer or a fork.

**Cost:** small but tedious; the macOS API surface is large.

---

## 15. Threat model in the repo

**Trap answered:** `07 §18`.

**Delta:**
- `SECURITY.md` at the project root with the threat model.
- Every IPC command's `#[command]` macro takes a `threat_class` annotation; the threat model document is generated from these.
- Adding a new threat class without updating the doc fails CI.

**Cost:** writing it once. Maintenance is automated.

---

## 16. Observability you can ship to users

**Trap answered:** `05 §14` (logging set up wrong).

**Delta:**
- `tracing` everywhere, structured.
- A built-in log viewer (Skia overlay) for users to inspect logs without DevTools.
- Crash reporter with consent flow, redaction (per `07 §11`), and de-symbolication on the server.
- `runtime support-bundle` command produces a zip with logs, config, runtime version, OS info — the file users attach to bug reports.

---

## 17. Frontend-framework-agnostic templates that actually demonstrate the runtime

**Trap answered:** `01 §6` (frontend conflated with runtime).

**Delta:**
- Templates for: vanilla TS, React, Solid, Svelte, Vue, **and** a Skia-native one.
- Each template is the *same demo app*, so users can compare.
- The Skia-native template demonstrates that "no frontend framework" is a real path.

---

## 18. A "this won't change" promise

**Trap answered:** `01 §11` (CLI grows verbs).

**Delta:**
- A documented stability tier per public API:
  - **Stable** — semver-major breaks only. The bulk of the surface.
  - **Unstable** — `#[unstable]` macros, must opt in. Free to break.
  - **Experimental** — behind a feature flag, not in the default build.
- The CLI follows the same rule. New verbs ship as `runtime experimental <verb>` first.

**Cost:** a quarterly review. The lack of one is what made Tauri's surface drift.

---

## Priorities

If only three of these get built in v1, the highest leverage:

1. **Capability codegen** (#3) — fixes the security and DX axis simultaneously.
2. **Zero-copy binary IPC** (#1) — the bottleneck Tauri can't escape.
3. **Hermetic cross-builds** (#4) — the CI cost most teams underestimate.

Skia-default (#2) is bigger than the other three combined and only worth it if "consistent native rendering" is a product pillar. If the answer is "we're fine with the WebView," skip it; the other 17 items still buy a real upgrade over Tauri.

---

## Cross-references

- Architecture-level traps these items answer: `01-architecture-bad-practices.md`.
- IPC traps: `02-ipc-bridge-bad-practices.md`.
- Render-path traps: `03-webview-and-native-rendering.md`.
- Native integration traps: `04-native-integration-bad-practices.md`.
- Rust coding traps: `05-rust-coding-bad-practices.md`.
- Build/distribution traps: `06-build-distribution-bad-practices.md`.
- Security traps: `07-security-bad-practices.md`.
- Existing project context: `findings/01-runtime-optimization.md`, `findings/02-skia-frontend-unified-architecture.md`, `production/tauri-reference/08-pain-points.md`, `production/long-roadmap/`.
