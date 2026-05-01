# 06 — Build & Distribution Anti-Patterns

`production/tauri-reference/03-build-and-bundle.md`, `04-updater.md`, `07-signing-and-notarization.md`, and `08-pain-points.md` cover what Tauri does. This file lists the choices to avoid if we're building the next runtime.

---

## 1. "Cross-build from one OS to all OSes"

It is a recurring marketing claim. Reality (per `08-pain-points.md` §"Cross-Compilation Friction"): targeting Windows requires a Windows runner for signing; targeting macOS requires Apple SDKs and an Apple-signed `codesign`; targeting Linux can be done from anywhere if you accept the version skew.

**Bad:** ship a "build for all platforms" command that silently produces unsigned artifacts on the wrong host, or fakes signing with a self-signed cert.

**Better:**
- Hermetic per-OS builds via `zig cc` or `cargo-zigbuild` for the *compile* step (this works).
- Make the *signing* step explicit and per-host. The CLI refuses to produce a "release" artifact without signing.
- A `--unsigned` flag for development; never the default.

---

## 2. Auto-downloading toolchains on first build

Tauri downloads WiX and NSIS to `%LOCALAPPDATA%\tauri\` on first run (`08-pain-points.md`). On firewalled CI this hangs forever. On airgapped builds it fails silently.

**Bad:** mandatory network at build time. No documented way to pre-stage.

**Better:**
- Pre-stage env vars (`WIX_PATH`, `NSIS_PATH`, `MAC_SDK_PATH`) documented in v1.
- A `runtime cache prefetch` command that downloads everything for a target without building.
- All toolchain downloads checksummed and pinned to a version in the runtime's lockfile.

---

## 3. Using WiX 3 for new MSI work

WiX 3 has been in maintenance mode for years; v4/v5 has a different toolchain and breaking config changes. Tauri's bundler is still on v3.

**Bad:** plan around WiX 3 in 2026. Plan to migrate "later."

**Better:** WiX 4/5 from day one, or use MSIX as the primary Windows packaging format with a fallback to MSI for enterprise. MSIX has its own pain (sandbox restrictions, store-gated by default), but it is what Microsoft is investing in.

---

## 4. Single bundle format per platform

`08-pain-points.md` documents that:
- `.deb`/`.rpm` updates aren't handled by the Tauri updater.
- AppImage updater can break with AppImageLauncher.
- MSI is per-machine only.
- `.exe` (NSIS) is per-user only by default.

Most teams need 2–3 formats per platform.

**Bad:** ship one format per platform (e.g. only `.deb`), tell users on Fedora to "use a third-party tool."

**Better:**
- Linux: `.deb`, `.rpm`, AppImage, Flatpak, and Snap as opt-in formats. Pick a primary; document the others.
- Windows: MSI for enterprise (per-machine), MSIX for Store, NSIS for per-user. The CLI builds whichever the user asks for.
- macOS: `.app` in `.dmg` (Developer ID), `.app` in `.pkg` (MAS), notarization checks for both.

---

## 5. `--deep` codesign on macOS

The `codesign` man page recommends `--deep` for nested bundles. Real-world experience (linked guides in research) is that `--deep` produces fragile signatures that break on small bundle changes.

**Bad:** `codesign --deep --force --sign "Developer ID..." MyApp.app`

**Better:** sign bottom-up. Inner Mach-Os first (helpers, frameworks, dylibs), then bundles, then the outer `.app`. `tauri-bundler` does this; if we replace it, replicate the order. Document the sequence.

---

## 6. Notarization as a CI afterthought

Notarization can take >1 hour. It can fail with cryptic errors (Error 65, "ticket not found", "validation failed for entitlement com.apple.security.X"). On first submission of a new team, it can take a day.

**Bad:** notarize in the same CI job as the build. The job times out after 60 minutes.

**Better:**
- Notarize in a separate job that polls.
- Cache notarization tickets — if the binary hash hasn't changed, reuse.
- Test notarization on every PR that touches entitlements; do not wait for release.
- Have a runbook for "notarization failed" with the top 5 fixes.

---

## 7. Hardened Runtime entitlements as a copy-paste

Hardened Runtime requires you to opt in (or out) of a fixed list of entitlements: `com.apple.security.cs.allow-jit`, `com.apple.security.cs.allow-unsigned-executable-memory`, `com.apple.security.cs.disable-library-validation`, etc. Each one is a security regression.

**Bad:** ship with `cs.allow-jit`, `cs.allow-unsigned-executable-memory`, `cs.disable-library-validation`, and `cs.disable-executable-page-protection` because Tauri's template did. You have effectively disabled Hardened Runtime.

**Better:**
- Default to none. Add only what's needed (e.g. `cs.allow-jit` if you embed V8).
- Document why each one is enabled; review at every release.
- Static-analyze: if you don't embed a JIT, `cs.allow-jit` is gone.

---

## 8. Windows code signing with a single cert held by one engineer

A code signing cert is an attack target. A standard EV cert costs $300–600/year and lives on a USB token by default.

**Bad:** the cert is on the lead engineer's laptop. They go on holiday; nobody can ship.

**Better:**
- Cloud HSM (Azure Key Vault, AWS CloudHSM, DigiCert KeyLocker, SignPath, etc.) — the key never leaves the HSM.
- Signing is a CI step that talks to the HSM via the official SDK.
- An audit trail of every signature with build number, hash, signer.
- Revocation runbook.

---

## 9. Auto-updater without rollback

An update breaks the app. You ship a hotfix. Some users were on the broken version for 4 hours and lost data; some apps now refuse to start because the bad updater corrupted itself.

**Bad:** unidirectional updater (apply, never roll back).

**Better:**
- A/B partition style: keep the previous version on disk, switch via a manifest.
- "Roll back to previous version" command in the app.
- Stop-list endpoint: a remote signal that this version should refuse to start (or self-rollback).
- Telemetry on first-launch success: if N% fail, halt the update rollout automatically.

---

## 10. Updater that fetches without verifying

Old Electron updaters had vulnerabilities where the updater could be tricked into installing a malicious binary by tampering with the update manifest.

**Bad:** the updater downloads `https://updates.example.com/v2.tar.gz`, checks a SHA256 from the same server, installs.

**Better:**
- Sign the update manifest, not just the binary. Public key shipped in the binary itself.
- Verify before extracting. Refuse to apply on signature mismatch.
- TLS pinning for the update endpoint.
- Tauri does this with Ed25519; copy the model.

---

## 11. Updater that needs admin

The user installs the app per-user. The updater needs admin to write to `Program Files`. Half of users hit a UAC prompt and abandon.

**Bad:** assume admin, prompt UAC every update.

**Better:**
- Per-user installs by default (NSIS, MSIX). Updater does not need elevation.
- For per-machine installs (MSI), updater either runs as a service (which has its own pain) or relies on the OS scheduler (`UpdateOrchestrator` task).
- Test the update flow as a standard user.

---

## 12. No reproducible builds

You ship `myapp v1.2.3`. A user reports a crash. You build `myapp v1.2.3` again to debug. The binary is different (timestamps, build path embedded, `CARGO_PKG_VERSION` differs). Symbols don't match the crashed user's stack trace.

**Bad:** every build is unique. Crash reports use raw addresses with no symbols.

**Better:**
- Reproducible builds: pinned toolchain (`rust-toolchain.toml`), `--remap-path-prefix`, deterministic timestamps, locked deps.
- dSYM/PDB files uploaded to a symbol server (Sentry, Backtrace, BugSplat, or a homebrew CDN) keyed by build ID.
- Crash reporter symbolicates remotely; user's crash report only contains the build ID.

---

## 13. Bundle includes the world

The `tauri/` resource folder, the `node_modules` left over from the dev build, source maps, .git/, the `.env` file the engineer forgot to delete.

**Bad:** the bundle is 200 MB because nobody audited what's inside.

**Better:**
- Explicit asset allowlist in the config (only this folder, only these globs).
- A `bundle inspect` command that lists every file with size, attribution.
- CI fails if bundle size grows >10% between releases without an explicit override.
- Source maps shipped to the symbol server, not in the bundle.

---

## 14. Per-platform binary that lies about its platform

A "universal" macOS binary that's actually only x86_64 with a fat header. A "Linux" binary that links against glibc 2.38 and dies on RHEL 8 (glibc 2.28).

**Bad:** build on Ubuntu 24.04 with system glibc, ship as "Linux x86_64", users on older distros segfault on launch.

**Better:**
- macOS: real `lipo` universal binary, tested on both architectures.
- Linux: build against the oldest target glibc you support (Ubuntu 20.04 for glibc 2.31, or `manylinux_2_28` containers). Or static-link with musl.
- Windows: target the right CRT version, and ship the redistributable installer as a prerequisite.
- Document the minimum OS version per artifact.

---

## 15. CI matrix that doesn't match release artifacts

The release builds on `macos-13` (x86_64) and `macos-14` (arm64). CI tests run on `macos-latest` (which today is `macos-14`, arm64-only). x86_64 release breaks; nobody noticed.

**Bad:** CI matrix is "what's free" instead of "what we ship."

**Better:**
- The CI matrix mirrors the release matrix exactly.
- Smoke-test the produced artifact (run the app, capture a screenshot) on every supported OS.
- Add the next-OS-version to the matrix early to catch breakage.

---

## 16. Plugin ecosystem with no version compatibility story

Runtime v1 has plugins. Runtime v2 has a new ABI. Now every plugin has to be re-released, the user gets a "plugin X requires runtime v1" error.

**Bad:** plugins compile against the runtime's internals; every runtime release breaks them.

**Better:**
- Stable C ABI for plugins, or WASM components (the `wit` model).
- Plugin manifest declares minimum/maximum runtime version.
- Runtime can run two side-by-side ABI versions for one major release transition.

---

## 17. Localisation as a bundling afterthought

Strings in code, hard-coded English. Two months before launch, a translator gets a CSV.

**Bad:** translate the UI, ignore the OS chrome (menu names, accessibility labels), ignore plurals, ignore RTL.

**Better:**
- ICU MessageFormat from day one for any user-visible string.
- `fluent-rs` or equivalent for runtime localisation.
- RTL mirroring of layout (logical `start`/`end` instead of `left`/`right`).
- Test in pseudo-locale (`Ⱡǿřęᶆ`) to catch un-localised strings.

---

## Summary

Build and distribution is where engineering hubris meets OS bureaucracy. Cross-OS from one host is a half-truth, signing is a cliff, the updater is a security boundary, and reproducibility is non-negotiable for support. Plan all four into v1 — they don't get easier later.
