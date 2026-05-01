# Choice: which installer formats per OS at v1.0?

This is one of the two load-bearing decisions in this epic. The other is `updater-protocol.md`. The question looks deceptively simple — pick a list of formats per OS — but the answer cascades into CI matrix size, signing pipeline complexity, supported-OS-version commitments, what enterprise customers we can plausibly serve, and how much of `01-cli/signer-and-publish.md` we have to teach about each format. Today none of these formats are produced. Whatever we commit to is greenfield work. This document lays out the candidate set, what each one costs to build and maintain, what each one buys for the user, and the question we need to answer.

**This document does not pre-decide.** When you've picked, tell me which formats and I'll write the consequences across `code-signing-cloud-hsm.md`, `cross-compilation.md`, and `01-cli/signer-and-publish.md`.

## What "shipping a format" actually means

For each format we commit to, the work is roughly: (1) make `carbon bundle` produce the format from the input artifacts; (2) wire signing into the bundle step or as a follow-on; (3) generate the updater archive variant for that format (`.app.tar.gz`, `.msi.zip`, `.AppImage.tar.gz` — see `carbon-ideas/production/tauri-reference/03-build-and-bundle.md§Updater Bundle`); (4) test installation, uninstallation, OS integration (Start Menu / Spotlight / Activities, file associations, URI schemes, autostart entries) on a clean VM; (5) document the developer-facing config in `carbon.toml`; (6) handle the format-specific edge cases (Linux glibc target, Windows admin-vs-user split, macOS notarization staple). Each format is somewhere between three and eight engineer-weeks of work depending on how much we lean on existing tooling.

That estimate is one of the reasons this is a CHOICE rather than "ship them all." The naive answer of "every popular format on every popular OS" is roughly forty engineer-weeks, which is most of v1's distribution budget on its own. We have to triage.

## What the source material assumes

The triage synthesis (`_archive/00-triage-synthesis.md§DIST-4`) commits to "Windows: NSIS per-user (default) + MSI per-machine (enterprise). WiX 4/5 (not 3). macOS: `.app` + `.dmg`. Linux: AppImage + `.deb` (Debian/Ubuntu). Defer: MSIX, RPM, Flatpak, Snap." That's a P0 v1.0 commitment in the archive. The bad-practises file (`carbon-ideas/bad practises/06§3`, §4) endorses WiX 4/5 over 3 and is explicit that "single bundle format per platform" is a regression — most teams need 2–3 formats per platform. The Tauri reference (`carbon-ideas/production/tauri-reference/03-build-and-bundle.md`) describes Tauri's actual choices, which align: NSIS + MSI + DMG + .deb + .rpm + AppImage as the supported set, with deferred mobile.

So the archive's decision is in the document already. This file's job is to articulate the choice clearly for you to confirm or revise, not to invent a new shape from scratch.

## Per-OS format inventory

### Windows

Five formats are realistic candidates: **NSIS, MSI (WiX), MSIX, Squirrel.Windows-style ClickOnce-ish, and bare-zip portable**. Of these, NSIS and MSI cover the practical ground; the other three are either declining or niche.

**NSIS** (`makensis`) is the de-facto standard for non-enterprise Windows installer authoring. It produces a `.exe` setup with a wizard UI, runs scripts at install/uninstall, registers with Add/Remove Programs, supports per-user and per-machine modes (or a runtime prompt to choose), and is what most JS-flavoured frameworks (Electron's electron-builder, Tauri 1, Tauri 2) lean on as the default. Per-user mode is critical: per `carbon-ideas/bad practises/06§11`, "updater that needs admin" is an anti-pattern. Per-user NSIS lets the updater write to `%LOCALAPPDATA%` without elevation, which means the auto-update flow does not produce a UAC prompt. This is the format the typical carbon-native app should ship as its default.

**MSI** (Windows Installer) is the format enterprise IT actually deploys. Group Policy can push an MSI silently across a domain; SCCM / Intune can manage it; corporate audit trails expect it. The MSI is per-machine only — there is no per-user MSI in Windows Installer's design — so the updater story for an MSI-installed app is different (either the updater runs as a service, or relies on `UpdateOrchestrator`, or asks the user to re-run the MSI; `09-distribution-and-updater/ab-rollback.md` covers the per-user-vs-per-machine split). MSI has historically been built with the WiX Toolset, which has a hard fork situation: WiX 3 has been in maintenance mode for years with a different toolchain, config, and build system than WiX 4 and 5. Tauri 2 still ships WiX 3 (`carbon-ideas/bad practises/06§3` flags this as the canonical anti-pattern). We commit to **WiX 4 or 5**. The build pipeline shells out to `wix` (the v4+ unified CLI) rather than the legacy `candle.exe + light.exe` pair. The Microsoft docs treat WiX 4+ as the path forward; we follow that path.

**MSIX** is what Microsoft is actually investing in for new-style packaging. It auto-handles per-user installs, runs in a soft sandbox, has a clean uninstall story, and is the format the Microsoft Store accepts. It also has serious operational pain: the sandbox restricts a class of behaviours that carbon-native plugins might need (raw filesystem access outside the package container, COM registration, kernel-mode driver installation), the format is store-gated by default for non-sideloaded distribution, and the developer-facing tooling is substantially more complex than NSIS. For v1 carbon-native, MSIX is more cost than benefit. We defer it. If a customer specifically needs Microsoft Store distribution at v2, we revisit; the `carbon bundle` interface should leave room for adding `--target msix` without re-architecting.

**Squirrel.Windows** (and its macOS counterpart) is what Electron originally used for auto-updates. Both projects are effectively unmaintained — the GitHub README says "this project is no longer being actively developed" for Squirrel.Windows, and Squirrel.Mac followed. Citing it here only because the Tauri reference (`carbon-ideas/production/tauri-reference/04-updater.md`) and the bad-practises file mention it as a cautionary tale. We do not adopt Squirrel-shape mechanics; the A/B partition pattern in `ab-rollback.md` is closer to Android's update model than to Squirrel's.

**Bare zip / portable exe** is what some projects ship as a "no-install" option. The `.zip` contains the binary, the user extracts it anywhere, runs it. No registry entries, no Add/Remove Programs, no auto-update without manual replacement. We're not pursuing this as a primary format because it doesn't integrate with Start Menu / file associations / autostart, and because the updater story is degenerate (the user manually replaces files). But it falls out for free as the "updater archive" inside the manifest — `carbon-mini.exe` plus the bundle, zipped — and that's how the auto-updater swap works underneath the user-facing installer. We get portable-zip for free as a side effect of the updater format; we just don't market it as a primary distribution channel.

The Windows commitment, then: **NSIS as default (per-user), MSI via WiX 4/5 as enterprise option (per-machine). Defer MSIX. Bare zip falls out as the updater archive format but isn't a marketed product.**

### macOS

Three real formats: **`.app` bundle, `.dmg` disk image, `.pkg` installer**. App Store distribution is its own world (`.pkg` signed for Mac App Store) and we defer it.

**`.app`** is the bundle format itself — a directory tree (`Contents/MacOS/`, `Contents/Resources/`, `Contents/Frameworks/`, `Info.plist`) that macOS treats as a single "application" object. Every macOS distribution pipeline produces a `.app` somewhere internally; the question is what wrapper goes around it for the end user to download.

**`.dmg`** (disk image) is the conventional download format. The user double-clicks the `.dmg`, Finder mounts it as a disk, the user drags the `.app` into `/Applications` (or wherever), and ejects the disk. Custom DMG layouts (background image showing the drag target, Applications folder alias inside the disk image, custom icon, custom window size) are the convention for "this is a polished commercial app" appearance. Tauri 2 builds DMGs via `create-dmg`; the carbon-bundler equivalent should drive `hdiutil` directly to avoid the bash-script dependency. The DMG is signed and notarized; the staple lives on the DMG itself, so even an offline-first launch works (Gatekeeper reads the staple without phoning home).

**`.pkg`** is the alternative — a wizarded installer that can run scripts at install and uninstall time, register with the macOS package database, and is the only path for Mac App Store distribution. Outside the App Store, `.pkg` is uncommon for desktop apps because it requires admin elevation (which fights the per-user install pattern that NSIS gives us on Windows) and because the user expectation on macOS is "drag to Applications." We do not need `.pkg` for v1. Apps that need MAS distribution at v2 add `.pkg` then.

The macOS commitment: **`.app` packaged in `.dmg` for Developer ID distribution. Defer `.pkg`. App Store distribution is not v1 scope.**

There's a separate concern: **universal binaries**. macOS runs on both x86_64 (Intel) and aarch64 (Apple Silicon). The choice is to ship two separate `.dmg`s (one per architecture, the user picks), or one universal binary that contains both architectures fat-merged via `lipo`. Tauri does both; the universal-binary path is `--target universal-apple-darwin`. Universal binaries are roughly 2× the on-disk size of a per-architecture binary but eliminate the user-facing "which one do I download?" decision. For v1, we ship universal binaries by default; the per-arch path is opt-in for size-sensitive deployments. This decision lives downstream in `carbon bundle` defaults, not in this CHOICE.

### Linux

Six realistic candidates: **AppImage, `.deb`, `.rpm`, Flatpak, Snap, tarball**. The Linux distribution landscape is fragmented enough that no single format covers all users; the question is which subset to commit to.

**AppImage** is the closest thing Linux has to a "double-click and run" format. A single `.AppImage` file contains the application plus its dependencies; the user makes it executable (`chmod +x`) and runs it; nothing is installed system-wide. AppImage supports auto-update via `zsync` sidecar files, which is how the Tauri AppImage updater works (`carbon-ideas/production/runtime-v1/03-publish-and-updater.md` references `zsyncmake` for delta-AppImage updates). The downside is integration: AppImages don't auto-register with the desktop menu (the user has to either run `appimagetool --integrate` or use AppImageLauncher); they don't get system file-association registration; some launchers hold file locks that confuse the in-place-replacement updater. For v1, AppImage is the right "works on most distros" choice; we accept the integration friction as the cost of distro-agnosticism.

**`.deb`** is the package format Debian, Ubuntu, and their derivatives use. The user installs via `apt install ./myapp.deb` (or by double-clicking in a graphical package manager). Auto-update on `.deb` is *not* in scope of carbon-native's updater — per `carbon-ideas/production/tauri-reference/04-updater.md`, ".deb / .rpm are not updatable via this plugin." The `.deb` user gets updates through `apt`, which means we publish to an apt repository (or a third-party one) and rely on the system package manager. That's a different distribution channel with different operational shape; we acknowledge it but don't try to wedge `.deb` into the carbon-updater design. Producing `.deb`s for Debian/Ubuntu users at install time is still worthwhile because that's what those users expect; we just punt on auto-update for them.

**`.rpm`** is the `.deb` equivalent for Fedora, RHEL, openSUSE, and CentOS. Same shape, same auto-update-not-in-our-scope caveat. The question is whether to commit to `.rpm` at v1.0 or defer. Per `_archive/00-triage-synthesis.md§DIST-4`, the archive defers RPM to post-v1. The argument for deferring: producing a correct `.rpm` requires either `rpmbuild` on a Fedora-ish host or the Rust `rpm` crate (which Tauri uses), neither of which is free in CI cost or operational complexity, and the `.deb` audience plus AppImage covers the median Linux user. The argument against deferring: enterprise Linux is RHEL, and RHEL users expect `.rpm`. We follow the archive's call: **defer `.rpm` to post-v1**, with a clear escape hatch (the `carbon bundle` interface should make adding RPM later a configuration change, not an architecture change).

**Flatpak** and **Snap** are the cross-distro sandbox-shaped formats. Flatpak is community-driven (Flathub is the canonical repository); Snap is Canonical-driven (Snap Store is the canonical repository). Both involve sandbox semantics (Flatpak's portals, Snap's confinement) that interact with carbon-native's plugin system in ways that need careful design. Both involve repository-submission processes that are not pure "publish a file." Both are cross-distro distribution channels rather than file formats per se. Per the archive's call and per `bad practises/06§4`, we defer Flatpak and Snap as opt-in formats post-v1. If a customer specifically asks for Flathub distribution at v2, we revisit.

**Tarball** (`.tar.gz` or `.tar.zst` containing the built binary plus assets) falls out as the updater archive format the same way bare-zip does on Windows. We get it for free; we don't market it as a primary distribution channel.

The Linux commitment: **AppImage with zsync sidecar for cross-distro auto-update; `.deb` for Debian/Ubuntu (no auto-update, system package manager handles updates). Defer `.rpm`, Flatpak, Snap.**

## What the candidate set per OS shapes up to

Bringing the per-OS calls together:

| OS | v1.0 formats | Deferred | Auto-update via carbon-updater? |
|---|---|---|---|
| Windows | NSIS (per-user, default), MSI via WiX 4/5 (per-machine, enterprise) | MSIX | NSIS yes; MSI partial (re-run MSI on update) |
| macOS | `.app` in `.dmg` (Developer ID) | `.pkg` (MAS) | yes |
| Linux | AppImage with zsync, `.deb` | `.rpm`, Flatpak, Snap | AppImage yes; `.deb` no (apt handles updates) |

The non-obvious commitments in this table:

1. **WiX 4/5, not WiX 3.** The Tauri-bundler-ships-WiX-3 situation is what `bad practises/06§3` calls out specifically. Microsoft's own MSI tooling is moving to WiX 4+ (the unified `wix` CLI), and ARM64 MSI authoring is substantially better in WiX 4+. We don't pay the migration cost later; we start at WiX 4+.
2. **Per-user NSIS as the Windows default**, not "both" or "per-machine." Per-machine installs require admin and break the auto-update-without-elevation pattern (`bad practises/06§11`). Enterprise still gets MSI; consumer gets NSIS-per-user. Tauri's "currentUser" mode for NSIS is what we commit to.
3. **Universal binaries on macOS by default.** Ship one fat `.app`/`.dmg` per release rather than two per-architecture artifacts. The user-facing simplicity is worth the 2× on-disk size, especially given carbon-native's overall small kernel.
4. **AppImage as the Linux default**, not `.deb` first. AppImage works on every distro out of the box; `.deb` works only on Debian-family. For a developer who has to pick one Linux format to ship, AppImage covers more users.
5. **No RPM at v1.** This is the most contestable call in the set. RHEL is real, Fedora is real, and `.rpm` is the correct format for those audiences. The argument for deferral is engineering bandwidth: RPM requires CI matrix coverage of a Fedora-ish host, the `rpm` crate or `rpmbuild` toolchain dependency, and signing via GPG with `~/.rpmmacros`. If the v1.0 priority is "the median desktop user can install carbon-native apps," AppImage + `.deb` serves them; `.rpm` is for the next 5% of Linux users and can wait.

## What changes at v1.5 and v2

The path past v1.0 is shaped to make adding formats incremental:

- **v1.5: RPM.** Lowest-effort post-v1 addition. Adds Fedora/RHEL audience without changing the signing or distribution architecture. ~3 weeks of work given the AppImage + .deb infrastructure already exists.
- **v1.5: Flatpak.** If demand. Flathub submission is a process unto itself; the Flatpak manifest format is well-documented; the sandbox semantics need design work for plugin compatibility. ~6 weeks.
- **v2: MSIX.** If a customer needs Microsoft Store distribution. Significant work because the sandbox model affects plugin design.
- **v2: Mac App Store via `.pkg`.** If a customer needs MAS. Significant work because MAS requires App Sandbox entitlements that affect plugin design (plugins doing arbitrary filesystem access can't ship to MAS).
- **v2+: Snap.** If demand. Snap Store has its own publication process; Canonical-specific.

The key invariant: `carbon bundle` should accept `--target <format>` for any of these without requiring a re-architecture. The bundler's internal abstraction is "given a built binary plus assets plus signing config, produce a format-specific output"; new formats are new implementations of that interface, not new pipelines.

## The question for you

Three sub-questions that stack:

**(1) Confirm the format set.** The archive commits to NSIS + MSI / `.app` + `.dmg` / AppImage + `.deb`. Is this still the right cut for v1.0, or do you want to change the priority? The realistic alternates: drop MSI (cuts enterprise Windows; saves WiX integration cost); drop `.deb` (forces Debian/Ubuntu users onto AppImage; saves the `.deb`-specific maintainer-script work); add `.rpm` (covers RHEL/Fedora at v1.0; adds CI matrix and GPG signing complexity).

**(2) Confirm the WiX version.** WiX 4 versus WiX 5. Both are post-v3-fork; both are actively maintained. WiX 5 is newer and has incremental improvements; WiX 4 has more mature production deployment evidence. The safe call is "WiX 4+ accepted, WiX 5 as it matures." If you want to commit specifically to WiX 5 from day one, that's a slightly higher-risk slightly higher-payoff call.

**(3) Confirm the per-machine vs per-user defaults.** Per-user NSIS as Windows default and per-machine MSI as enterprise option is the recommended split. The alternate is "NSIS supports both modes via runtime prompt," which Tauri's NSIS template does and which produces a slightly worse UX (the user sees an install-mode dialog they don't understand) in exchange for one binary covering both audiences. The clean call is the dual-format split; the unified-binary call is incrementally cheaper to maintain.

When you've decided, tell me which formats and which versions, and I'll write the consequences into `code-signing-cloud-hsm.md` (signing pipeline per format), `cross-compilation.md` (which formats need which native hosts), and `01-cli/signer-and-publish.md` (which `--target` values `carbon bundle` supports).

## Comparison with what other frameworks do

For calibration:

- **Tauri 2**: NSIS + MSI (WiX 3) + `.dmg` + `.deb` + `.rpm` + AppImage + mobile (Android `.apk`/`.aab`, iOS `.ipa`). Broadest set; pays the cost in CI complexity and toolchain breadth. The MSIX gap is notable; the WiX 3 stance is what we explicitly diverge on.
- **Electron (electron-builder)**: NSIS + MSI + Squirrel.Windows + `.dmg` + Mac App Store + `.deb` + `.rpm` + AppImage + Snap + Flatpak. Even broader; reflects Electron's enterprise-app dominance and willingness to ship complexity. We are deliberately narrower.
- **Flutter desktop**: minimal first-party packaging support; community plugins handle MSIX, `.dmg`, AppImage. Not a useful precedent for our situation.
- **Slint**: minimal first-party packaging support; relies on the user's own packaging tools. Not a useful precedent.
- **Microsoft's own apps** (Visual Studio Code, Microsoft Teams desktop): MSI + `.deb` + `.rpm` + Snap + `.dmg` + DEB. Microsoft skips NSIS (because WiX/MSI is their own tooling lineage); we diverge because NSIS-per-user gives us the auto-update-without-admin story.

The carbon-native commitment is "Tauri's set minus the most operationally expensive formats, plus WiX modernisation." That's a defensible v1 position.

## Open sub-questions

1. **Universal binary by default on macOS, or per-arch as default?** Universal is 2× on-disk size but one user-facing artifact. Per-arch is half the size but two downloads. Lean: universal by default; per-arch is opt-in for `carbon-canvas`-using apps where 2× of a wgpu-bearing plugin matters.
2. **Default install location per OS?** NSIS per-user defaults to `%LOCALAPPDATA%\Programs\<App>`; MSI per-machine to `%PROGRAMFILES%\<App>`; macOS to `/Applications`; AppImage has no install location (it's a portable file); `.deb` to `/usr/bin` and `/usr/share/applications`. These are conventions but worth being explicit in `carbon.toml` defaults.
3. **Code signing requirements per format?** All Windows formats need Authenticode. macOS `.app`+`.dmg` needs codesign + notarization. AppImage *can* embed a GPG signature (via `appimagetool --sign`) but the signature isn't verified by the OS at launch — verification is opt-in. `.deb` is signed at the apt-repository level (signed `Release` file), not on the `.deb` itself. The signing pipeline differs significantly across these. Detailed in `code-signing-cloud-hsm.md`.
4. **The `--target` flag's value space?** Probably `nsis`, `msi`, `app-dmg`, `appimage`, `deb`, plus `updater` (which produces the updater archive variant for the chosen target). Tauri's bundle target list (`nsis`, `msi`, `app`, `dmg`, `deb`, `rpm`, `appimage`) is the obvious precedent. We mostly match Tauri's vocabulary so existing knowledge transfers.
5. **Do we ever ship a "raw zip" target as a marketed product?** Decision: no, we don't market it. It exists internally as the updater archive format. If users want a portable zip, they can extract from the NSIS installer or use the AppImage directly; no first-party portable-zip channel.
