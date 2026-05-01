# A/B partitions and crash-counted auto-rollback

This is a feature brief, not a CHOICE. The shape is settled by the archive's DIST-1 commitment (`_archive/00-triage-synthesis.md§5.F`) and by the convergent advice in `carbon-ideas/features/architecture/15§D-144` (A/B partition with crash-counted auto-rollback) and `carbon-ideas/bad practises/06§9` (auto-updater without rollback is a top anti-pattern). Both the architecture file and the bad-practices file land on the same answer; this brief writes down what the answer means in carbon-native's specific context.

The summary up front: an A/B partition layout in the per-user install directory, two version slots that coexist on disk, a tiny launcher stub that picks which slot to run, a crash counter persisted to OS keystore that triggers auto-rollback if the new version fails to reach first frame in N consecutive launches, a stop-list endpoint that can refuse known-bad versions remotely, and per-user installs by default so the updater never assumes admin elevation. None of this exists today; it's all v1.0 work.

## Why A/B at all

The v1.0 worst-case-scenario this is designed for: a developer publishes carbon-native app version 1.2.4 to the stable channel. The new version has a bug that crashes on startup on Windows 11 23H2 — a configuration the developer didn't test on. The release was rolled out at `--rollout 100`, so within a few hours, every user on stable starts crashing. The developer notices, scrambles to publish 1.2.5 with a fix. But the users who already crashed on 1.2.4 are stuck: their app crashes before it can check for updates. They have to either manually reinstall (most won't) or wait for the developer to push a fix through whatever side-channel they can reach (email? blog post? Twitter?). For 4–24 hours, the app is broken for those users. Some will lose data. Many will write off the app permanently.

The mitigation is A/B: install 1.2.4 alongside 1.2.3 (don't replace 1.2.3), have a tiny launcher decide which to run, count crashes of 1.2.4, after N consecutive crashes (the user double-clicked the icon, the app crashed, repeat), the launcher silently switches back to 1.2.3 on the next click. The user never sees the crash; from their point of view, the app updated overnight and just kept working. The developer ships 1.2.5 the next day; once 1.2.5 is published with the fix, the launcher picks it up on the next update cycle and the cycle resumes.

This is what every modern OS's update mechanism does. Android has A/B partitions for system updates. iOS has staged installs. ChromeOS has dual-partition root. Windows Update has rollback semantics. The pattern is well-trodden. Carbon-native applies the same pattern at app scope.

The reason A/B is worth the cost (~2× on-disk size for the previous version) is that it converts "one bad release" from an irreversible disaster into a recoverable hiccup. Per `bad practises/06§9`, "auto-updater without rollback" is a top distribution anti-pattern; A/B is the corresponding right pattern.

## On-disk layout

The install directory (per-user, per `installer-formats.md`'s NSIS-default decision) contains three top-level objects: a stable launcher stub, two version-named slots, and a small state file.

```
%LOCALAPPDATA%\Programs\MyApp\          (Windows per-user)
~/Library/Application Support/MyApp/    (macOS)
~/.local/share/MyApp/                   (Linux, except AppImage which is portable)

├── myapp.exe               (the launcher stub — small, stable)
├── current.toml            (state: which slot is active, crash counters)
├── slots/
│   ├── 1.2.3/
│   │   ├── carbon-mini.exe
│   │   ├── bundle.qbc.zst
│   │   ├── plugins/
│   │   │   ├── carbon-clipboard.dll
│   │   │   └── ...
│   │   └── manifest.toml
│   └── 1.2.4/
│       ├── carbon-mini.exe
│       └── ...
├── userdata/                (the user's app data — survives slot swaps)
│   ├── settings.toml
│   └── ...
└── update-staging/          (transient — where new versions land before promotion)
```

The launcher stub `myapp.exe` is tiny (~50–100 KB), exists at a stable path the OS knows about (Start Menu shortcut, `.app`'s `Contents/MacOS/MyApp`, Linux's `/usr/local/bin/myapp` symlink), reads `current.toml` to pick which slot to launch, increments a "boot in progress" counter, exec's the slot's `carbon-mini.exe`. When the slot's kernel reaches first frame, it fires a "boot succeeded" callback to the launcher stub via a one-shot IPC (or via clearing the in-progress counter directly). If first frame doesn't arrive within a timeout, the launcher considers it a crash on the next start and increments the failure counter; after N consecutive failures, it switches the active slot to the previous one.

The launcher is deliberately small and stable — it's what gets shortcut-ed from Start Menu, it's what file associations point at, it's what other apps invoke when they shell out. The launcher rarely changes; the version-bearing slots change every release. This separation keeps OS-registration brittleness contained.

The two slots are the active version and the previous version. Each slot is a complete carbon-native install: kernel, bytecode bundle, all required plugins. After a successful update, the active slot becomes the new version and the previous active becomes the "previous" slot. The slot before that gets garbage-collected after a configurable retention window (default: 7 days, then deleted on next update). At any time there are at most two slots on disk plus a transient staging directory; the worst-case disk footprint is roughly 2× one version's size plus staging.

The `userdata/` directory is the app's persistent state — settings, databases, cached files. It lives outside the slots, so swapping between 1.2.3 and 1.2.4 doesn't lose user data. This means the userdata schema has to be forward- and backward-compatible across at least one minor version (so 1.2.4 can write data that 1.2.3 can still read after a rollback). This is a real engineering constraint on app authors; we document it in the framework's data-migration patterns. The carbon-native runtime itself doesn't impose userdata schemas — apps own their own data — but the rollback story creates the requirement.

`update-staging/` is where new versions land during download. The updater downloads to `update-staging/<new-version>/`, verifies the ed25519 signature against the manifest, verifies the SHA-256 of each artifact, and only then atomically moves the staged directory into `slots/<new-version>/` and updates `current.toml` to point at the new slot. The atomic-move pattern means a power loss mid-download can't leave a partial slot — either the move completes and the new slot is whole, or it doesn't and the staging directory is garbage-collectable next launch.

## The crash-counted auto-rollback algorithm

The state machine the launcher implements:

```
on launch:
  read current.toml → active_slot, in_progress_count, last_successful_version
  if in_progress_count >= N (default N=3):
    rollback: active_slot = previous_slot, in_progress_count = 0
    log("auto-rollback from {bad_version} to {previous_slot} after {N} failed launches")
  in_progress_count += 1
  write current.toml
  exec slots/{active_slot}/carbon-mini.exe

on first-frame-callback (from kernel, after successful frame paint):
  in_progress_count = 0
  last_successful_version = active_slot
  write current.toml
```

Several details that matter:

**N is configurable, default 3.** Three consecutive failed launches trigger rollback. This is conservative: "the user double-clicked the icon, nothing happened, they double-clicked twice more, then it rolled back" is a 30-second user experience. Setting N higher reduces false positives (the user crashed because their laptop's running out of memory, not because the new version has a bug); setting it lower catches more genuine bugs faster. Default 3 is the value the archive's commitment implies; tunable per app via `carbon.toml [updater] crash_threshold = N`.

**First-frame callback, not "kernel started" callback.** The success signal is "the renderer painted a frame and presented it" — not "the kernel process started," because a kernel that starts and then deadlocks is still broken. Tying success to first-frame ensures we count actual user-visible success, not just process spawning.

**The counter is sealed to OS keystore in v1.5+ but a regular file in v1.0.** Per `04-security-and-capabilities/`, anti-rollback counters should be sealed to OS keystore (DPAPI on Windows, Keychain on macOS, secret-service on Linux) so that an attacker who can write to the install directory can't reset the counter. For v1.0 we ship the file-based counter (simpler, faster to land); v1.5 adds the keystore sealing. The threat model for the file-based counter is "trusted developer, well-behaved users on non-malicious systems," which is fine for v1.0 per `00-the-frame/what-we-are-not.md§Not a runtime for arbitrary untrusted code`.

**Rollback is silent, not user-prompted.** When the launcher detects N consecutive failures and switches slots, it does so without showing a dialog. The user expectation is "the app works"; surfacing "we rolled back from a broken version" creates anxiety without giving the user actionable information. A telemetry-style log entry exists (in the user's app log directory) for developers debugging post-mortem, but the user-facing experience is "the app started normally."

**A successful first-frame on the rolled-back version doesn't immediately re-attempt the new version.** Once we've rolled back, we stay rolled back until either (a) a newer version is published and the updater fetches it, or (b) the user manually re-attempts via a "check for updates" command. We don't oscillate between versions; one rollback per failed update.

## The stop-list endpoint

A separate but complementary mechanism: the developer can publish a "stop-list" entry for a version that's beyond rollback's scope. The archive (`§5.F DIST-1`) lists this as "stop-list endpoint that can refuse a known-bad version."

The flow: developer publishes 1.2.5. Bug discovered. Developer runs `carbon publish yank 1.2.5` (per `01-cli/signer-and-publish.md`). The yank command publishes a stop-list entry to a well-known URL (`https://updates.example.com/stop-list-stable.json` or similar). The running kernel checks the stop-list at the same cadence it checks the manifest (once per 24 hours, configurable). If the running version appears in the stop-list, the kernel does one of two things:

1. **If a previous slot is available**: silently roll back to the previous slot on next launch.
2. **If no previous slot is available** (e.g., user's first install was the bad version): show a dialog explaining the situation, prompt to update or close. The dialog text is generic ("This version of MyApp has been withdrawn. Please install the latest version.") with a link to the developer's update page.

The stop-list signature uses the same ed25519 key as the manifest, so an attacker who can publish a stop-list entry has already compromised the signing key — at which point they can do worse things than yank versions. The stop-list is a remote kill-switch under the same trust assumption as the updater itself.

The stop-list URL is fetched over HTTPS with the same cert-pinning and TLS-pinning as the manifest URL. Failure to fetch the stop-list (network down, server unreachable) is treated as "no entries" — we don't fail-closed and refuse to start the app, because that would mean a network outage equates to a denial of service for every carbon-native app that uses the feature. We fail-open and re-check next time.

## Per-user installs and why they're load-bearing here

Per `bad practises/06§11`, "updater that needs admin" is a top anti-pattern. The reason is straightforward: if the install location is `C:\Program Files\MyApp\` (per-machine), writing to it requires admin elevation; the auto-updater therefore needs to either (a) run as a service with elevated privileges, (b) prompt UAC for every update, or (c) defer updates to a background scheduler that has its own pile of cross-OS quirks. Per-user installs put the install directory in the user's own profile (`%LOCALAPPDATA%`, `~/Library/Application Support/`, `~/.local/share/`); the user already has write access; the updater never needs elevation; UAC never appears.

Per the installer-formats commitment (`installer-formats.md`), NSIS-per-user is the Windows default. MSI-per-machine is available for enterprise but the auto-updater story for MSI is degraded — either it doesn't auto-update (admin manually re-runs the MSI), or it relies on `UpdateOrchestrator` task scheduling, or it runs as an elevated service. Each of these is an enterprise-IT decision, not a framework decision; we provide hooks (`carbon.toml [updater] mode = "service" | "user-scheduled" | "manual"`) but don't pick a default for MSI.

The macOS path uses `~/Library/Application Support/` (or wherever the developer-configured app data goes); the `.app` bundle itself lives in `/Applications` (which the user typically owns) but the slots-and-state directory lives in user-writable space. macOS is comparatively well-behaved here.

The Linux path is split: AppImage is portable and lives wherever the user put it (any user-writable location); the AppImage updater (per `carbon-ideas/production/runtime-v1/03-publish-and-updater.md`) replaces the running AppImage file in place using `zsync` for delta updates. `.deb` installs to `/usr/bin` which requires root; auto-update for `.deb` is not in carbon-native's scope (apt handles it). So the per-user assumption holds for AppImage and is moot for `.deb`.

## OS-specific swap mechanics

The atomic file replacement that switches slots and stages new versions has different mechanics per OS, all of which `carbon-mini` plus the launcher have to handle. Per `_archive/00-triage-synthesis.md§5.F DIST-1`:

**Windows: `MoveFileEx` with `MOVEFILE_DELAY_UNTIL_REBOOT` flag** for the case where the binary is locked. But for the A/B model, the running version is in the *previous* slot; the new version is staged separately; the swap is updating `current.toml` — which is just a small file the launcher reads, not a binary in use. Most of the time, swap doesn't require a reboot or even a wait. The `MoveFileEx` machinery is the fallback for edge cases where a slot directory needs to be deleted while in use (we usually don't delete; we mark for GC and clean up later).

**macOS: `NSFileCoordinator`** for atomic directory replacement when needed, but again the A/B model usually just updates state files. The `.app` bundle itself doesn't need to swap — the launcher inside `Contents/MacOS/MyApp` exec's the right slot.

**Linux AppImage: `execve` self-replacement.** The AppImage file itself is the binary; updating the AppImage means writing a new file and `execve`-ing it. `zsync` produces the new AppImage from the old one plus a small delta; the kernel keeps the old AppImage's file descriptor open (Linux semantics: once a file is open and in use, deleting/replacing it doesn't unmap the running process); on next launch the new AppImage runs.

**Linux non-AppImage:** non-applicable; we don't auto-update `.deb`.

The launcher stub abstracts these so the rest of carbon-native doesn't need to care. The launcher is Rust, ~1k lines, three OS-specific paths; it's the first thing that runs on every launch.

## Failure modes and what we do about them

What can go wrong with this scheme, and the planned response:

- **The crash counter file gets corrupted (disk full, partial write).** Treat as "no data" and reset to known-good state (active_slot = whatever current.toml says, in_progress_count = 0). Don't fail-closed.
- **Both slots fail to start.** Worst case: current version crashes, rollback to previous, previous also crashes (because of an OS update or a corrupted dependency). After N failures of the previous slot, surface a recovery dialog: "MyApp can't start. Please reinstall from <URL>." We don't try a third slot back; two slots is the commitment.
- **Disk full during update staging.** Detect early; abort the update; clean up staging directory; re-attempt next cycle. Surface to the user only if disk-full persists across multiple cycles.
- **Update server returns a manifest with an artifact URL that 404s.** The download fails; the staging directory is empty; the active slot is unchanged. Re-attempt next cycle.
- **The new version reaches first frame but crashes 30 seconds later in steady-state.** This is outside the auto-rollback window. The user sees a crash. We don't roll back; the user reports the bug; the developer publishes a fix. Auto-rollback only catches cold-start failures; steady-state regressions are the developer's responsibility to fix forward.
- **The user manually edits `current.toml` to point at a non-existent slot.** Launcher detects "slot directory missing," falls back to most-recently-known-good slot. If no good slot, shows recovery dialog.
- **The user moves the install directory.** OS shortcuts and file associations break; we can't help with that. The launcher path is fixed at install time and doesn't try to re-resolve.
- **A plugin in the new slot can't load (DLL missing, ABI mismatch).** Plugin load is part of the kernel's startup; if it fails, the kernel doesn't reach first frame; the launcher counts it as a failed launch and eventually rolls back. The plugin loader emits structured error logs (per `01-cli/error-ux.md`) so the developer can see what failed post-mortem.
- **An OS update changes platform behaviour after our auto-rollback completed.** The previous slot now also doesn't work. Re-launch counts failures; when previous slot also reaches the threshold, recovery dialog. This is rare but does happen (a Windows feature update breaking a class of apps; a macOS major version deprecating an API).

## Per-app vs framework-wide updates

A subtle distinction. Carbon-native has two updateable things:

1. **The user's app** (the one the user installed; the kernel + bundle + plugins specific to that app). This is what `carbon publish app` ships and what this entire epic is about.
2. **The carbon-native framework itself** (the kernel binary, the standard plugins, the CLI). This is updated separately and has its own keys.

This document is about (1). The kernel binary inside the user's app is the developer's responsibility — they shipped 1.2.3 with whatever version of carbon-mini they built against. When they update to 1.2.4, they've also potentially updated their carbon-mini version. Each app's update is a complete swap of its own A/B slot.

Framework-wide updates (the developer-facing CLI and SDK) are a separate concern handled by the framework's own update mechanism. That's typically `cargo install carbon` or `npm install -g @carbon/cli` or whatever channel — out of scope for this epic. We don't auto-update users' apps to a new framework version; the developer rebuilds and re-publishes against the new framework.

## Telemetry: what we collect and what we don't

Per `00-the-frame/what-we-are-not.md`, carbon-native has no first-party telemetry. The auto-rollback mechanism is local: the crash counter lives on the user's disk; the rollback decision is made by the launcher with no network call; the developer learns about rollbacks only if they instrument their own crash reporting (which is opt-in and the developer's choice).

The one exception is the stop-list fetch, which is a network call to the developer's update endpoint. That's necessarily networked because the stop-list is a remote signal. The fetch is the same shape as the manifest fetch (one HTTPS GET per polling cycle); it doesn't include any user-identifying information beyond what the HTTP request inherently leaks (IP address, User-Agent string).

## Cross-references

- **`updater-protocol.md`**: the manifest format and signature shape this rollback machinery operates on.
- **`channels-and-rollouts.md`**: the channel and rollout-percentage decisions that determine which version a given user sees.
- **`code-signing-cloud-hsm.md`**: the signing pipeline that produces the artifacts the slots install.
- **`01-cli/signer-and-publish.md`**: the `carbon publish yank <version>` verb that publishes stop-list entries.
- **`04-security-and-capabilities/code-signing-strategy.md`**: the in-binary `.carbon_sig` verification that runs on every kernel boot inside a slot — independent of A/B rollback but composes with it (a tampered binary fails `.carbon_sig`, doesn't reach first frame, contributes to the crash counter, eventually rolls back).
- **`installer-formats.md`**: the per-user vs per-machine split that determines whether the updater can write to the install directory without elevation.

## Open sub-questions

1. **What's the right N for crash threshold?** Default 3 per the spec, configurable per app. Worth A/B-testing in real usage if we can. Some apps might want 5 (more tolerance for genuine system-side flakiness); some might want 2 (faster rollback for known-fragile updates).
2. **How long do we keep old slots around?** The doc says 7 days then GC. Worth tuning. Bigger retention = more disk; smaller retention = faster reclaim of disk but no rollback past one version.
3. **Does rollback notify the developer?** Probably no, since carbon-native has no telemetry. But the developer can opt in via a per-app crash-reporting plugin. The framework provides hooks (`window.onRollback`?) that an app can listen to and report through its own channel.
4. **When the user starts the app and rollback happens, do we tell them?** Default: silent. Option: a small one-time toast on launch ("MyApp was rolled back to a stable version. Updates are paused until a new release is available."). Lean: silent default, opt-in toast via `carbon.toml [updater] notify_rollback = true`.
5. **What's the launcher binary's signature situation?** The launcher has its own `.carbon_sig`, but it's signed independently of the slot kernels. Each slot has its own `.carbon_sig` for its own kernel. The launcher's signature is verified by the OS code-signing layer (Authenticode etc.); the slot kernels' `.carbon_sig` is verified by the launcher before exec. Two layers of trust; both required.
6. **Cross-platform consistency: do all three OSes get A/B?** Yes for Windows (NSIS per-user) and macOS (`.app` bundle) and Linux AppImage. No for Linux `.deb` (which is system-package-manager territory and out of carbon-updater scope per `installer-formats.md`).
7. **What happens to the userdata directory across major version bumps?** Userdata schema compatibility is the app developer's responsibility. The framework provides patterns (versioned migrations, fallback-to-default) but doesn't enforce them. Documented in `15-documentation-and-onboarding/`.
8. **Does the launcher have its own update path?** It must, because the launcher is what reads `current.toml` and exec's slots — if the launcher itself is broken, A/B can't help. Likely answer: the launcher is part of the OS-installed bundle (signed by Authenticode etc.); updates to the launcher require a fresh installer download and aren't part of the auto-update flow. So launcher updates are infrequent (bug fixes only) and gated by user re-install. This is acceptable because the launcher is small and stable; most update churn is in the kernel and bundle, which the slots handle.
