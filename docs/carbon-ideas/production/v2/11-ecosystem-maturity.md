# Ecosystem Maturity

v1 ships a registry. v2 makes it a place users go.

## 11.1 Plugin marketplace UI in `carbon` CLI

**Goal.** `carbon plugin browse` is the discovery channel new users actually use.

**What ships.**
- `carbon plugin browse` — interactive TUI (built with the same Char primitives, run as a small Carbon app over stdio): browsable list, search, capability summary per plugin, install with one keystroke.
- `carbon plugin info <name>` — non-interactive info dump (versions, ABI, capabilities, signature, downloads).
- `carbon plugin trust <name>` — explicit trust pin: "I have audited version X of plugin Y; warn me if it changes." Pinned in the lockfile.
- A web UI mirroring the same data (separate from the CLI but backed by the same registry API).
- The marketplace shows: plugin tier (Rust/Zig/WASM/JS — items 3.1-3.2), declared capabilities, signature status, downloads, last update.

**Why now.** The registry was v1 plumbing; v2 makes it a product.

**Risks.** Spam / typo-squatting. Mitigation: registry has a moderation surface; first-party plugins ship under a reserved namespace (`@carbon/*`).

**Effort.** M.

## 11.2 First-party plugin set shipped with v2

**Goal.** A new app's first 80% of needs is met by `@carbon/*` plugins, audited and shipped by the Carbon team.

**What ships** (each as a separate package, all installed by default in `carbon create --full`):

| Plugin | Capability surface | Notes |
|---|---|---|
| `@carbon/plugin-sqlite` | `sqlite:open`, `sqlite:read`, `sqlite:write` | Bundles SQLite; per-DB capability scope |
| `@carbon/plugin-fs` | `fs:read`, `fs:write` (path-scoped) | v1 had this in proto form; v2 productionises |
| `@carbon/plugin-http` | `http:fetch:<host>` | Per-host capability; respects system proxy |
| `@carbon/plugin-notifications` | `os:notify` | Toast/banner per platform |
| `@carbon/plugin-tray` | `os:tray` | System tray + menu |
| `@carbon/plugin-menu` | `os:menu` | App menu, context menu |
| `@carbon/plugin-shell` | `shell:exec:<allowlist>` | Allowlisted commands only |
| `@carbon/plugin-dialog` | `os:dialog` | File picker, message box |
| `@carbon/plugin-clipboard` | `os:clipboard:read`, `:write` | Read gated per-window |
| `@carbon/plugin-keyring` | `os:keyring:<service>` | OS-native secret store |
| `@carbon/plugin-biometrics` | `os:biometrics` | TouchID / WindowsHello / Linux fingerprint where available |
| `@carbon/plugin-pty` | `os:pty` | Backs Stdlib's Terminal (7.2) |
| `@carbon/plugin-tree-sitter` | none (in-process parsing only) | Backs CodeEditor (7.3) |
| `@carbon/plugin-lsp` | `network:loopback`, `process:spawn:<server>` | LSP client |
| `@carbon/plugin-updater` | `network:fetch:<update-server>` | v1 plugin, hardened |

**Why now.** v1 shipped templates; ecosystem-via-template doesn't scale. A maintained first-party set sets the quality floor for third-parties.

**Risks.** Maintenance burden. Mitigation: every plugin has a designated maintainer; plugins without an owner enter "community-maintained" status with explicit warning.

**Effort.** L (multi-engineer; many small plugins).

## 11.3 Plugin discoverability and trust signals

**Goal.** A user can tell at a glance whether a plugin is safe to install.

**What ships.**
- Trust badges on the marketplace: "First-party", "Verified author" (DNS-verified domain), "Audited" (linked report), "Reproducible build" (rebuild matches published artefact).
- Capability summary: every install asks "this plugin requests `fs:write:home`; allow?" with consequences spelled out.
- Reverse lookup: "what installed plugins use capability X?" — answer via `carbon plugin who-needs <cap>`.

**Why now.** Without trust signals, a marketplace is a malware bazaar.

**Risks.** False sense of security from badges. Mitigation: badge definitions are public, falsifiability documented.

**Effort.** M.

## 11.4 Templates and starters

**Goal.** `carbon create` offers more than a counter-app.

**What ships.**
- `carbon create --template <name>` with: `counter`, `dashboard` (uses Table 7.4), `editor` (uses CodeEditor 7.3), `terminal` (uses Terminal 7.2), `chat` (uses RichText 7.1 + http plugin), `desktop-shell` (multi-window choreography from item 5).
- Templates are versioned; `--template chat@1.2` pins.
- A community-templates registry parallels the plugin registry.

**Why now.** Onboarding is friction; templates are the cheapest fix.

**Risks.** Template rot (stale versions, broken examples). Mitigation: CI runs `carbon create` for every template against latest engine on every release.

**Effort.** M.

## 11.5 Versioning matrix made navigable

**Goal.** A plugin author knows which engine versions and DSL versions their plugin works with.

**What ships.**
- `carbon plugin compat <name>` prints the compatibility matrix.
- Registry stores compat metadata per plugin version.
- DSL version, ABI version, engine version, plugin SDK version are all surfaced (the v1 polish checklist defined the matrix; v2 makes it queryable).

**Why now.** With four version axes, the matrix is unmanageable in human heads.

**Risks.** Stale matrices. Mitigation: registry validates compat on publish; mismatches are warnings to the publisher.

**Effort.** S.

## 11.6 Ecosystem summary

| Item | Effort |
|---|---|
| Marketplace UI (CLI + web) | M |
| First-party plugin set | L |
| Trust signals | M |
| Templates | M |
| Compat matrix tool | S |

---

## File-set summary

This document and its siblings define Carbon v2:

- `00-overview.md`, `01-performance.md`, `02-dsl-evolution.md`, `03-plugin-model.md`, `04-sandbox-and-security.md`, `05-multi-window-and-process.md`, `06-devtools-v2.md`, `07-stdlib-v2.md`, `08-mobile-prototype.md`, `09-web-target.md`, `10-standards-and-interop.md`, `11-ecosystem-maturity.md`.
