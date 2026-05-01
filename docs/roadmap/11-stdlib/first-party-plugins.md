# Choice: which 10 first-party plugins ship in v1.0?

This is the load-bearing decision in the stdlib epic. Every v1 app's deployed size, every v1 app's capability surface, every v1 app's feature ceiling depends on which plugins exist as `@carbon/plugin-*` and which are left to third parties (or to nobody).

This document lays out the candidate set, what each one buys, what each one costs in binary size and maintenance, what comparable projects ship, and the question for you to decide which 10 (or fewer, or more) make the v1 cut. **It does not pre-decide.** When you've chosen, tell me which set and in what priority order, and I'll write the consequences across this epic, `03-plugin-system/`, and `04-security-and-capabilities/`.

## Why "10" and why "first-party"

Two separate questions hidden inside the same number.

**Why ten and not five, or fifteen?** The source material's STDLIB-2 (`_archive/00-triage-synthesis.md§5.G`) says ten, splitting into five P0 and five P1. The v2 ecosystem doc (`production/v2/11-ecosystem-maturity.md§11.2`) lists fifteen for v2. The reason ten works as a v1 number is that it covers roughly the 80% of capability needs across the desktop-app shape (filesystem + network + clipboard + dialogs + tray + menu + notifications + shell + storage + auto-update) without committing the team to maintaining a sprawling fleet. Fifteen is too many for a five-engineer team to maintain at quality. Five leaves obvious gaps that everyone hits.

**Why first-party at all?** Two reasons. First, the plugin ABI is unproven until plugins exist that actually use it. The first-party set is the integration test — if we can't write `@carbon/plugin-sqlite` cleanly against our own ABI, the ABI is broken. Second, first-party plugins set the quality floor for third parties. A community plugin written by one person on weekends should be measurably worse than `@carbon/plugin-fs`. If first-party plugins are sloppy, third-party plugins will be sloppier, and the ecosystem's quality bar collapses to whatever the worst widely-used plugin looks like. (This is the lesson React Native learned: NativeBase's launch quality determined the ecosystem's expectations for years.)

There's a third reason that's more strategic: we want to keep the plugin ABI honest. If the carbon-native team only writes the kernel and never writes against its own ABI, the ABI accumulates assumptions that "work for us" but break external authors. The first-party plugins keep us honest.

## The candidate set

The list below is the union of what `_archive/00-triage-synthesis.md§5.G STDLIB-2` and `production/v2/11-ecosystem-maturity.md§11.2` propose. It's 15 plugins. v1.0 picks 10 from these; v2 fills in the rest.

I'll go through each candidate with: what it does, what it weighs, what it depends on, what the maintenance burden looks like, and what comparable frameworks ship.

### `@carbon/plugin-fs` — filesystem access

**What it does.** Read files, write files, watch directories, list directory contents, stat. Path-scoped — the capability declaration restricts which paths the plugin will touch.

**Weight.** Very small. The Rust-side implementation is mostly `std::fs`; the binary is dominated by serde + the kernel ABI glue. Probably 80–150 KB per platform DLL.

**Depends on.** Path-scope capability machinery in `04-security-and-capabilities/` (`fs.read: paths=["./data/**"]`). Without good path-scoping, this plugin is either dangerous or unusable.

**Maintenance burden.** Low. The Rust filesystem APIs are stable. Cross-platform path quirks (Windows long paths, macOS resource forks, symlinks) take some attention up front, then mostly settle.

**Comparable projects.** Tauri ships `tauri-plugin-fs`. Electron has `fs` directly via Node. Both have path-scoping issues that have produced real CVEs (Electron's `app.relaunch` + arbitrary path was the famous one). We can probably get this right by being narrower: every API is path-scoped from day one, no `cwd`-relative defaults.

**Priority.** Effectively non-negotiable. An app framework that can't read files isn't.

### `@carbon/plugin-http` — HTTP client

**What it does.** `fetch`-shaped HTTP client. GET, POST, PUT, DELETE, headers, body, JSON, multipart. Per-host capability scope (`http.fetch: hosts=["api.example.com"]`).

**Weight.** Substantial. `reqwest` + `rustls` is around 1.8–2.2 MB on Linux, 1.5–2.0 MB on macOS, 2.0–2.5 MB on Windows (cert store integration adds size). This is the *single largest* candidate plugin by binary size. Without it, apps that need HTTP get HTTP from where? Either we ship it, or every app vendors curl, or nobody ships networking at all.

**Depends on.** Per-host capability machinery. Cert store integration per platform (macOS/Windows have OS cert stores; Linux varies). Optional: HTTP/2, HTTP/3 — start with HTTP/1.1+2, add /3 in v1.5 if anyone asks.

**Maintenance burden.** Medium. `reqwest` has good upstream maintenance. Cert store quirks per OS are annoying. The TLS surface (rustls vs system) is a perennial debate.

**Comparable projects.** Tauri ships `tauri-plugin-http` (uses reqwest). Electron has `net` module. The `fetch` shape is ubiquitous; the binary cost is unavoidable for any framework that ships TLS.

**Priority.** Non-negotiable. An app framework that can't make HTTP requests isn't useful in 2025.

**Subquestion: split into `http-client` and `http-server`?** The triage-synthesis archive flags this (`_archive/00-triage-synthesis.md§Open question 6`). My read: client only at v1, server at v1.5+ as `@carbon/plugin-http-server`. Most apps need client; few need to host. Splitting now is over-engineering.

### `@carbon/plugin-dialog` — native OS dialogs

**What it does.** File-open, file-save, directory-pick, message box, confirm. Native OS dialogs (Win32 `IFileDialog`, NSOpenPanel, GTK / KDE Portal on Linux). Returns paths the user selected; the path-grant flows through the capability layer.

**Weight.** Small. The cross-platform glue is the bulk; the OS dialog is OS-provided. Probably 100–250 KB per platform.

**Depends on.** Capability machinery: when the user selects a file, the app gets a one-shot `fs.read` grant for that path. This is the user-mediated capability pattern that makes path-scoping work in practice — the user picked the path, so the grant is implicit.

**Maintenance burden.** Medium. The Linux side (GTK + KDE + portal-only sandboxed environments) is a perennial source of paper cuts.

**Comparable projects.** Tauri's `tauri-plugin-dialog`. Electron's `dialog`. Every framework ships this. Skipping it is not feasible.

**Priority.** Non-negotiable.

### `@carbon/plugin-clipboard` — system clipboard

**What it does.** Read text from clipboard, write text to clipboard. Optionally images, optionally other formats (HTML, RTF). Read is gated per-window: the user has to perform a paste action (Cmd-V, Ctrl-V, paste menu) for the read to succeed; programmatic read without user action is denied. Write is unrestricted (apps can put things on the clipboard freely).

**Weight.** Small. Per-OS clipboard APIs plus text encoding. 80–150 KB per platform.

**Depends on.** Per-window UI gesture detection for read-gating. This is a kernel + plugin coordination point.

**Maintenance burden.** Low–medium. Clipboard format quirks per OS (Windows has a hundred CF_ formats; macOS has UTI; Linux has X11 selections + Wayland). Text + image is enough for v1.

**Comparable projects.** Tauri's `tauri-plugin-clipboard-manager`. Electron's `clipboard`. Every framework ships this.

**Priority.** Non-negotiable.

### `@carbon/plugin-updater` — auto-update

**What it does.** Check for updates against an updater manifest URL (the one `carbon publish` produces). Download, verify signature, apply (full-image update), restart. Channel awareness (stable, beta).

**Weight.** Medium. The crypto (ed25519 verification, hash check) is small. The download (resumable, progress-reporting) is the bulk. Probably 250–400 KB.

**Depends on.** `09-distribution-and-updater/` for the manifest format and updater protocol. The plugin is the runtime-side counterpart of `carbon publish`.

**Maintenance burden.** Medium. Updaters are how frameworks ship security CVEs; this one needs to be careful, and the rollback story has to work. Per-platform install permissions (admin on Windows for system-installed apps, user-level for portable) are real.

**Comparable projects.** Tauri's `tauri-plugin-updater`. Electron's `autoUpdater` (part of core, not a plugin). Sparkle on macOS, Squirrel on Windows.

**Priority.** Non-negotiable. Without an updater, an app shipped in v1.0 can never get fixes. Dead on arrival.

### `@carbon/plugin-tray` — system tray icon

**What it does.** Add an icon to the system tray (Windows notification area, macOS menu bar, Linux StatusNotifierItem). Click handlers, tooltip, optional menu (uses the menu plugin).

**Weight.** Small–medium. Per-OS APIs are different shape. Linux is the painful one (X11 vs Wayland vs StatusNotifierItem support varies wildly per desktop environment). 200–300 KB.

**Depends on.** Optionally `@carbon/plugin-menu` for the right-click menu. The tray plugin can stand alone for click-only behaviour.

**Maintenance burden.** Medium. Linux variance is the long tail. Some Linux desktops just don't support tray icons in 2025 (GNOME by default); the plugin needs to detect and degrade.

**Comparable projects.** Tauri's tray support is in core. Electron has `Tray`. Bun has nothing (not a UI framework). Slint has nothing. Most frameworks ship tray.

**Priority.** Non-negotiable for "background app" use cases. Optional otherwise. Probably ships.

### `@carbon/plugin-menu` — app menus and context menus

**What it does.** Build the app menu (macOS top-of-screen menu bar, Windows in-window menu bar, Linux varies). Build context menus that appear at a position. Handle menu item clicks. Keyboard shortcut binding.

**Weight.** Small–medium. 200–300 KB. Linux is again the long tail (Wayland's menu support is uneven).

**Depends on.** Window plugin for the parent-window association. Keyboard binding integration with the input system.

**Maintenance burden.** Medium. macOS menu bar is the most demanding (system-defined items, About, Services menu, dock menu). Getting it right is a few weeks of work then largely settled.

**Comparable projects.** Tauri's menu support. Electron's `Menu`. Every desktop framework ships this.

**Priority.** Non-negotiable. macOS apps without a working menu bar look broken.

### `@carbon/plugin-notifications` — OS notifications

**What it does.** Send a notification to the OS notification centre (Windows Action Center, macOS Notification Center, Linux notify-send / freedesktop). Title, body, icon, optional actions, optional sound.

**Weight.** Small. 100–200 KB.

**Depends on.** Capability `os.notify`. Permission flow on macOS (the OS asks the user the first time).

**Maintenance burden.** Low–medium. The macOS permission flow is the most fiddly part (you have to handle "user denied" gracefully).

**Comparable projects.** Tauri's `tauri-plugin-notification`. Electron's `Notification`. Universal feature.

**Priority.** Non-negotiable for user-facing apps.

### `@carbon/plugin-shell` — execute external commands

**What it does.** Spawn an external command, with arguments, with stdin/stdout/stderr piping. Allowlisted by the capability declaration (`shell.exec: commands=["git", "rg"]`). No arbitrary `bash -c` — every command is named and the args are validated.

**Weight.** Small. The `std::process::Command` wrapper plus the capability checking. 100–200 KB.

**Depends on.** Allowlist capability machinery. This is the highest-trust plugin in the set; the capability shape has to be airtight.

**Maintenance burden.** Medium. Every misuse of shell.exec is a potential RCE in someone's app. Documentation about how to use it safely is more important than for any other plugin.

**Comparable projects.** Tauri's `tauri-plugin-shell`. Electron's `child_process` (no allowlist; this has been a CVE source). Tauri's allowlist model is the right one and we should mimic it.

**Priority.** Non-negotiable for any app that does developer-tool work, build automation, etc. Could plausibly defer to v1.5 if the team is small, but most "I want a desktop app" use cases hit this within a month.

### `@carbon/plugin-sqlite` — embedded SQL database

**What it does.** Open a SQLite database, query it, mutate it. Per-database capability scope (`sqlite.open: paths=["./app.db"]`). Ships with bundled SQLite (statically linked into the plugin).

**Weight.** Substantial. SQLite itself is around 1 MB; with the Rust binding (`rusqlite` or `sqlx`) and our glue, probably 1.2–1.5 MB per platform.

**Depends on.** Path-scoped capability. Migration story (how schema versions are managed) is a question for the plugin's API surface, not the kernel.

**Maintenance burden.** Low. SQLite is impossibly stable. The Rust binding is mature.

**Comparable projects.** Tauri's `tauri-plugin-sql` (supports SQLite, Postgres, MySQL — Postgres+MySQL are network clients, separate binary cost). For v1 we ship SQLite only; Postgres is a v1.5+ separate plugin.

**Priority.** Non-negotiable. SQLite is the right answer for ~90% of desktop app persistence per `production/ecosystem/07`. Without it, every app rolls a JSON-file store, badly.

## The five candidates that didn't make the source material's first cut

The v2 ecosystem doc adds five more for v2. They're worth considering for v1 but most would push the team over capacity:

### `@carbon/plugin-keyring` — OS-native secret store

**What it does.** Read/write secrets to the OS keychain (macOS Keychain, Windows Credential Manager, Linux libsecret / kwallet).

**Weight.** Small (~150 KB). **Maintenance.** Medium (Linux desktop variance again). **Priority.** Important for any app that handles credentials. Could be v1 or v1.5.

### `@carbon/plugin-biometrics` — TouchID / WindowsHello / Linux fingerprint

**What it does.** Trigger an OS biometric prompt; receive yes/no; never see the underlying biometric.

**Weight.** Small (~100–200 KB). **Maintenance.** Medium (per-OS APIs are different shape). **Priority.** Niche for v1; defer to v1.5+.

### `@carbon/plugin-pty` — pseudo-terminal

**What it does.** Spawn a pty (pseudo-terminal), pipe to a `<Terminal>` component. Backs the v2 stdlib Terminal primitive.

**Weight.** Small (~150–250 KB). **Maintenance.** Medium. **Priority.** Pairs with `<Terminal>` which is v2 stdlib. So this plugin is v2.

### `@carbon/plugin-tree-sitter` and `@carbon/plugin-lsp`

Both back the v2 `<CodeEditor>` stdlib component. Both are v2 by construction.

## What a "v1.0 first-party plugin set" looks like by priority

Working from the analysis above, here's how the candidates rank:

**Tier 1 — non-negotiable.** The framework is broken without these. Ten or so candidates, all at this tier:
- `fs` — every app needs filesystem.
- `http` — every app needs network.
- `dialog` — every app needs file pickers.
- `clipboard` — every app needs paste.
- `updater` — without it, no app can ship a fix.
- `menu` — without it, macOS apps look broken.
- `notifications` — every user-facing app shows toasts.
- `sqlite` — every app needs persistence.

That's 8.

**Tier 2 — strongly preferred.** Apps in obvious categories need these:
- `tray` — for background apps. Required for any "lives in the menu bar" pattern.
- `shell` — for developer tools, build orchestration, integrations.

That's 10. This is the natural cutoff for "the v1.0 ten."

**Tier 3 — defer to v1.5 or v2.** Real demand, but the team is bandwidth-bound:
- `keyring` — credentials. Could be tier 2 if the auth-shape app is a v1 priority.
- `biometrics` — niche.
- `pty` — backs v2 stdlib Terminal.
- `tree-sitter` — backs v2 stdlib CodeEditor.
- `lsp` — backs v2 stdlib CodeEditor.

## Where this list comes out vs Tauri's

Tauri's v2 first-party plugin set is illustrative as prior art. Tauri ships these as `tauri-plugin-*`:

- fs, http, dialog, clipboard-manager, updater, notification, shell, sql (sqlite/postgres/mysql), store (KV), os (system info), process, log, websocket, deep-link, single-instance, autostart, barcode-scanner (mobile), biometric (mobile), cli (parses argv), positioner (window positioning), stronghold (encrypted secret store), upload, window-state, persisted-scope.

That's about 20+ official plugins. We're proposing 10 for v1, with the same shape but tighter scope. The ones we don't pick up:

- **`store`** (KV) — overlaps with `sqlite`. We don't need both at v1; SQLite covers KV use cases. Tauri ships both because some users want KV without SQL.
- **`os`** (system info, paths, hostname, locale) — useful but not blocking. The kernel exposes a few of these directly; the plugin layer can grow if needed.
- **`process`** — Tauri's "spawn a process" plugin is mostly subsumed by `shell` in our model; the rest is API niceness we can defer.
- **`log`** — file-based logging. Not a plugin in our shape; logging is a runtime concern that lives in `runtime/observability`.
- **`websocket`** — overlaps with `http`'s WebSocket support (which we'd put inside `@carbon/plugin-http` rather than as a separate plugin).
- **`deep-link`** — URL scheme registration. The kernel handles this directly because deep-link routing happens before any plugin loads.
- **`single-instance`** — the windowing layer's job, not a plugin.
- **`autostart`** — niche; defer to v1.5.
- **`barcode-scanner`, `biometric`** — mobile-shape; we don't have mobile in v1.
- **`cli`** — argv parsing. Not desktop-stdlib shape; apps that need it use a JS arg parser.
- **`positioner`, `window-state`** — windowing concerns, lives in the windowing layer not as a plugin.
- **`stronghold`** — encrypted store. Niche; KV + own encryption suffices for v1.
- **`upload`** — covered by `http` plus `fs`.
- **`persisted-scope`** — lockfile of dynamically-granted FS scopes (from file dialogs). We bake this into `dialog` + `fs` interaction, not as a separate plugin.

The point: Tauri's surface is 20+ because they've evolved over years and added niches. Our v1 surface should be 10, ten that *every* desktop app actually needs. We can grow to 15 by v2 and 20 by v3.

## Where this list comes out vs Electron's

Electron has fewer "plugins" because so much is exposed directly via Node + their own modules. The functional equivalents:

- `fs`, `process`, `child_process`, `dgram`, `crypto`, `tls`, `http`, `https`, etc. — Node stdlib, free.
- `dialog`, `Menu`, `Tray`, `Notification`, `clipboard`, `shell`, `nativeTheme`, `globalShortcut`, `powerMonitor`, `screen`, `app`, `BrowserWindow` — Electron core, all in the kernel.
- `autoUpdater` — Electron core, ships with squirrel-shape.

Electron's distinction is that "everything's in the box" — the kernel is hundreds of MB. We can't do that and keep Bet 1. The first-party plugin set is the carbon-native answer to "what Electron gives you in the kernel, we give you as 10 small downloads."

## Where this list comes out vs VS Code's built-in extensions

VS Code is a useful prior art for "what does a curated first-party set look like for an editor?" Their built-in extensions (which is approximately the same idea — first-party, ships with the product, sets quality bar for third-party) include: language support for ~50 languages, git, npm, theme defaults, debugger adapters, terminal, search, settings UI, welcome page. Hundreds of small things, each maintained by the VS Code team.

That works for VS Code because they have a 50-engineer team and a 10-year head start. We don't. Ten plugins is the right number for our team scale.

## The real question

The question isn't "should we ship `fs` and `http`?" — those are obvious yeses. The question is: **at the margin, which 10 plugins do we commit to maintaining for the v1.x cycle?**

A "first-party plugin" carries an ongoing maintenance commitment. Every minor OS update can break the Linux notification path. Every Windows security update can break the keychain integration. Every SQLite release we want to track requires a plugin re-build and re-sign and re-upload. Maintenance is not a one-time cost; it's a per-quarter cost roughly proportional to the number of first-party plugins.

Practical scenarios:

**Scenario A: aggressive 10.** Ship all of `fs`, `http`, `dialog`, `clipboard`, `updater`, `tray`, `menu`, `notifications`, `shell`, `sqlite` for v1.0. Maintenance commitment: ~20 hours per month across the team for OS-update tracking, security patches, bug fixes. New features per quarter: low. This is what `production/v2/11-ecosystem-maturity.md§11.2` and `_archive/00-triage-synthesis.md§5.G STDLIB-2` jointly recommend. It's the obvious answer if the team has the capacity.

**Scenario B: conservative 5.** Ship only `fs`, `http`, `dialog`, `updater`, `clipboard` for v1.0; defer `tray`, `menu`, `notifications`, `shell`, `sqlite` to v1.1 or v1.2. Maintenance: ~10 hours per month. Cost: macOS apps without `menu` look broken at launch. Apps that need persistence reach for third-party SQLite, which doesn't exist yet. This is the "we don't have the team" scenario; it's worse for adoption than Scenario A.

**Scenario C: split rollout.** Ship `fs`, `http`, `dialog`, `clipboard`, `updater`, `menu`, `notifications`, `sqlite` (eight plugins) for v1.0; ship `tray` and `shell` at v1.1 once the v1.0 dust settles. Maintenance for v1.0: ~15 hours/month. This is the realistic compromise — eight is enough for a credible v1, the remaining two ship a few weeks later. Probably what we actually do regardless of which scenario we pick formally.

**Scenario D: ten plus keyring.** All of Scenario A, plus `keyring` for credential-handling apps. Eleven plugins. The credential-handling story is increasingly important; lots of v1 apps will hit "I need to store an OAuth token securely" and the answer should not be "write your own". This adds the eleventh plugin to the maintenance pool but covers a real gap.

## Order-of-priority within the 10

If we ship the 10 of Scenario A, but staggered by readiness, the order is:

1. **`fs`** — first, because every other plugin probably touches files.
2. **`dialog`** — second, because it pairs with `fs` (file pickers grant FS scope).
3. **`http`** — third, because every "fetch some data" app needs it.
4. **`clipboard`** — fourth, small and self-contained.
5. **`menu`** — fifth, because macOS-app-without-menu is unshippable.
6. **`notifications`** — sixth.
7. **`updater`** — seventh, but this one has a dependency: needs `09-distribution-and-updater/` to settle the manifest format first.
8. **`tray`** — eighth, with the Linux-variance caveat.
9. **`shell`** — ninth, with extra docs about the security model.
10. **`sqlite`** — tenth, the largest single binary cost; ships last because it's the biggest.

Or alternatively, if we want to front-load the smallest plugins to demonstrate quick wins: `clipboard`, `notifications`, `dialog`, `fs`, `menu`, `tray`, `shell`, `http`, `sqlite`, `updater`. Same 10, different rollout cadence.

## What the call comes down to

Three sub-questions:

**(1) Is the v1.0 first-party set 5, 8, 10, or 11?** Source material recommends 10. My read: 10 is the right answer if we have the team capacity; 8 is the realistic answer if we don't; 5 is too few and 11 is fine if `keyring` matters to your target apps.

**(2) Is `http` one plugin or split into client/server?** Recommend one plugin (client only) for v1; server as a separate plugin if/when needed. Splitting now is over-engineering.

**(3) What's the maintenance ownership model?** Per `production/v2/11-ecosystem-maturity.md§11.2`, every plugin should have a designated maintainer; plugins without an owner enter "community-maintained" with explicit warning. Decide who owns each before shipping.

When you've decided on the count, the priority order, and the ownership model, I'll write the consequences across `03-plugin-system/` (each plugin is a real test of the ABI) and `04-security-and-capabilities/` (the union of capability declarations is the corpus codegen has to handle).

## Open sub-questions

1. **Do the plugins ship as one signed bundle each, or as a meta-bundle (`@carbon/stdlib-plugins`) that pulls in all 10?** Meta-bundle is convenient; per-plugin is honest about size. Almost certainly per-plugin — the kernel discipline is undermined if developers can `pnpm add @carbon/stdlib-plugins` and accidentally drag in 8 MB.
2. **Cross-platform parity guarantees — every plugin works on every supported OS, or some plugins are platform-specific?** Recommend strict parity for v1.0 (every plugin works on macOS, Windows, Linux). If a plugin can't ship on a platform (e.g., Linux tray on GNOME), it ships with a documented degradation, not by being absent.
3. **Versioning of first-party plugins relative to the framework — locked-step or independent?** Locked-step (every plugin's v1.x matches framework's v1.x) is simpler to reason about; independent allows plugins to ship fixes faster. Probably locked-step at minor (1.0, 1.1, 1.2), independent at patch.
4. **Who pays for cloud HSM integration in `updater` plugin?** The cloud-HSM signing flow has a cost question; `09-distribution-and-updater/` owns this but the updater plugin needs to consume whatever they decide.
5. **Plugin signature verification at install vs at load — every load, or once at install?** Per-load is more secure but adds startup latency; per-install is faster but requires a hardened install path. `03-plugin-system/sandboxing-tiers.md` should answer this; the first-party plugins are the corpus that exercises it.
6. **What about a `@carbon/plugin-window` that exposes window-creation as a plugin instead of a kernel API?** Argument for: keeps the kernel smaller. Argument against: every app uses windows; making the most universal feature a plugin is awkward. Probably not — windowing stays in the kernel, plugins are for capabilities the kernel doesn't have.
