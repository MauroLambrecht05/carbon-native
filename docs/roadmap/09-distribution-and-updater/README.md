# 09 — Distribution and updater

Everything between "the build produced a binary" and "a user is running version 1.2.3 with version 1.2.4 staged for next launch." The work in this epic is the difference between a project that has a kernel and a project that ships to people. Today none of it exists. We can produce `carbon-mini.exe` and the bytecode bundle for an app, and that's where the road ends — there is no installer, no signing pipeline, no notarization workflow, no updater client, no channel manifest, no rollback story, no symbol server, no cross-build infrastructure. A new user cannot install a carbon-native app today; a developer cannot ship one. This epic is the work to fix that.

## Why this is its own epic

Distribution and update are conceptually distinct from "the build pipeline" (`05-build-pipeline/`) and from "the CLI verbs that drive the pipeline" (`01-cli/`). The build pipeline turns source into artifacts; the CLI orchestrates that turning; this epic turns artifacts into things users receive and continue to receive over time. The artifacts that come out of `carbon build` are unsigned, unbundled, unwrapped — a raw `carbon-mini.exe` plus a bytecode bundle plus a few plugin DLLs sitting in a `dist/` directory. That's not what the user installs. The user installs a `.msi` or an `.app` or an `.AppImage` that has been signed, notarized where the OS demands, registered with the OS for Start Menu / Spotlight / Activities integration, and that knows how to phone home and update itself.

The reason this is hard is not because any single piece is hard — there's a thirty-year track record for each one (Authenticode dates to 1999, Apple notarization to 2018, AppImage to 2004) — but because the pieces have to compose correctly. A signed binary that isn't notarized is rejected by macOS Catalina+. A notarized binary whose entitlements don't match what the binary actually does crashes at runtime. A signed installer whose updater doesn't verify the manifest signature is a known-since-2017 RCE channel. A working updater that doesn't have rollback turns one bad release into a permanent denial-of-service. Every link in the chain has a way to fail silently, and the ways are all different per OS.

The other reason this epic stands alone is sequencing. Most of `01–08/` can be worked on in any order; you can refine the renderer while the build pipeline is being polished. Distribution and update have a hard prerequisite: until signing exists, nothing past the developer's laptop is meaningful. v1.0 cannot ship without DIST-1 (per the archive's prioritisation in `_archive/00-triage-synthesis.md§5.F`). This is one of the two epics — the other is `02-binary-size-and-cold-start/` — that has unconditional v1.0-blocking work in it.

## What's actually in here

This epic is opinionated in shape but open in two specific calls. The shape is: Tauri-style ed25519 signed manifests, A/B partitions with crash-counted auto-rollback, per-user installs by default, cloud HSM signing via `signCommand` passthrough, separate notarization CI job that polls and staples. The two open calls are which installer formats we ship at v1.0 (`installer-formats.md`) and what updater protocol shape we commit to (`updater-protocol.md`). Both are CHOICE files; neither pre-decides.

The non-CHOICE work is feature-brief shape, because the engineering shape is already settled by the broader frame. Per `_archive/00-triage-synthesis.md§2.6`, the load-bearing call is **Tauri-shape ed25519 + signed manifest + A/B partition for v1; full TUF deferred to v3+ if enterprise asks; Sigstore Rekor as a v2 transparency option**. That call is load-bearing because TUF's five-role offline-root infrastructure (3-of-5 humans in different jurisdictions, hardware HSMs, daily timestamp rotation, key ceremonies recorded) is a multi-year operational practice, not a v1 ship. Carbon-native is one team. Tauri ships at one team's scale and uses ed25519. We do the same. If a customer ever shows up demanding TUF, we revisit; the source-material proposal in `carbon-ideas/features/security/12-update-mechanism.md` lays out what that would cost, and `_archive/00-triage-synthesis.md` records the rejection for v1 explicitly.

The feature-brief files are: `code-signing-cloud-hsm.md` (per-OS signing with cloud HSM passthrough — Authenticode + Azure Key Vault / DigiCert KeyLocker / SignPath, codesign + notarytool with poll-and-staple in a separate CI job, GPG-detached on Linux); `ab-rollback.md` (A/B partition, crash-counted auto-rollback that refuses to launch if the first N starts crash, stop-list endpoint that refuses known-bad versions, per-user installs by default); `channels-and-rollouts.md` (stable + beta channels for v1 with nightly deferred until there's an audience for it, `--rollout N` percentage gating, updater key rotation via cross-signed keyring); `reproducible-builds.md` (`rust-toolchain.toml` pinning, `--remap-path-prefix`, deterministic timestamps, vendored sensitive deps, dSYM/PDB → symbol server keyed by build ID); and `cross-compilation.md` (cargo-zigbuild for the compile step, GUI signing still on each target's native host).

## Files in this epic

- **`README.md`** — this file.
- **`installer-formats.md`** — **CHOICE.** Which native installers per OS at v1.0? NSIS + MSI on Windows; `.app` + `.dmg` on macOS; `.deb` + AppImage on Linux. Defer MSIX, RPM, Flatpak, Snap. WiX 4 or 5 (not WiX 3). The choice is which subset to commit to and what to defer; the document lays out the cost-benefit per format.
- **`code-signing-cloud-hsm.md`** — feature brief. The signing pipeline per OS, the three signature levels (internal `.carbon_sig`, OS code signature, updater manifest signature), and the cloud HSM passthrough story. Cross-references `04-security-and-capabilities/code-signing-strategy.md`, where the in-binary `.carbon_sig` and plugin signing live. Cross-references `01-cli/signer-and-publish.md` for the CLI verbs that orchestrate this work.
- **`updater-protocol.md`** — **CHOICE.** Tauri-shape ed25519 + signed manifest as the recommended v1 path versus full TUF five-role offline-root infrastructure as a v3+ deferral. Sigstore Rekor as a v2 transparency option. The choice is whether to commit to the simple correct thing now or pre-invest in the heavy correct thing.
- **`ab-rollback.md`** — feature brief. A/B partition layout, crash-counted auto-rollback (refuse if the first N launches crash), stop-list endpoint that can refuse known-bad versions remotely, per-user install assumption.
- **`channels-and-rollouts.md`** — feature brief. Stable and beta channels at v1.0; nightly deferred until there's an audience that needs it. `--rollout N` percentage gating using stable installation-id hashing. Updater key rotation via cross-signed keyring inside the manifest.
- **`reproducible-builds.md`** — feature brief. `rust-toolchain.toml` pinning, `--remap-path-prefix`, deterministic timestamps, vendored sensitive deps. Without it, crash dumps from production are useless because the symbols don't match. dSYM/PDB upload to a build-id-keyed symbol server.
- **`cross-compilation.md`** — feature brief. cargo-zigbuild as the cross-compiler tool. `zig cc` as a toolchain dependency, not as the host language for the CLI — `01-cli/language-choice.md` rejects writing the CLI in Zig and that rejection is load-bearing here. GUI signing must still happen on each target's native host.

## Where the cross-references go

This epic is unusually cross-referenced because almost every file here touches another epic. The references point at:

- **`01-cli/signer-and-publish.md`**: the user-facing verbs. `carbon signer generate/sign/verify` and `carbon publish app` are how a developer drives this epic. The verbs live there; the formats live here.
- **`04-security-and-capabilities/code-signing-strategy.md`**: the in-binary `.carbon_sig` section that the runtime verifies on every boot, and the plugin signing flow that uses the same ed25519 infrastructure.
- **`01-cli/language-choice.md`**: rejects writing the CLI in Zig but accepts `zig cc` as a cross-compiler toolchain dependency — that distinction is the whole frame for `cross-compilation.md`.
- **`02-binary-size-and-cold-start/`**: the kernel-extraction work has to land before installer-format work matters at scale; you don't want to ship a 6.3 MB binary inside a 1.5 MB-targeted installer story.
- **`03-plugin-system/distribution-format.md`**: the plugin signed-tar bundle uses the same ed25519 key infrastructure as the app updater. `carbon publish plugin` is parallel to `carbon publish app`.
- **`16-performance-baselines/`**: the CI guards that prevent installer size regressions and update-cycle latency regressions.

## What this epic does NOT cover

A few things people will reach for that live elsewhere:

- **The CLI verbs themselves.** `carbon signer`, `carbon publish`, `carbon bundle`, `carbon icon` — those are `01-cli/`. This epic owns what the verbs produce and consume; it doesn't own the verbs' surface.
- **The internal `.carbon_sig` runtime verification.** That's `04-security-and-capabilities/code-signing-strategy.md`. The runtime check on every boot is a security concern, not a distribution concern.
- **Plugin signing.** The plugin signed-tar bundle, the publisher pubkey in `carbon.toml [publishers]`, the per-plugin anti-rollback counter — those live in `03-plugin-system/distribution-format.md`. We share key infrastructure with them but we don't own their format.
- **Telemetry.** There is no telemetry shipped with carbon-native by default. Per `00-the-frame/what-we-are-not.md`, we don't have first-party telemetry. The only thing the updater phones home for is the channel manifest at the user's configured endpoint.
- **The docs site deployment.** Docs publishing is `15-documentation-and-onboarding/`. This epic is about app artifacts, not about how the docs site itself ships.

## Status snapshot

Today: nothing exists. There is no `carbon signer`, no `carbon publish`, no `carbon bundle`. There is no installer of any kind. The CI runs on Windows mostly, occasionally on Linux, and has no macOS coverage. There is no Apple Developer ID, no Authenticode certificate, no GPG keypair, no ed25519 signing key. There is no symbol server, no SBOM emitter, no reproducible-build infrastructure. Crash dumps from a production binary today would be unsymbolicated raw addresses — useless.

Per the archive's effort estimates: DIST-1 (signing + ed25519 updater + A/B rollback) is L (8 weeks). DIST-2 (reproducible builds + symbol upload) is M (3 weeks). DIST-3 (cargo-zigbuild) is S (1 week). DIST-4 (per-OS bundle formats) is L (6 weeks). The epic totals roughly 16–20 weeks of focused engineering, achievable as v1.0-blocking work but not parallelisable into a single sprint by a single person.

## What v1.0 success looks like

A new user on each of Windows 10+/11, macOS 12+, Ubuntu 22.04+ can:

1. Visit a release URL and download a signed installer in their OS's native format (NSIS or MSI; `.dmg`; `.AppImage` or `.deb`).
2. Install it with no SmartScreen warning, no Gatekeeper rejection, no `chmod +x` ritual.
3. Run the app from Start Menu / Spotlight / Activities.
4. Receive an automatic background update within 24 hours of a new release being published with `--rollout 100`.
5. Survive a deliberately-bad release: install version 1.2.3, the developer publishes a 1.2.4 that crashes on launch, the carbon-mini auto-rollback kicks in after the first N failed launches, the user is back on 1.2.3 with no manual action.
6. Survive a published-then-yanked release: developer publishes 1.2.5, discovers a critical bug, runs `carbon publish yank 1.2.5`, the stop-list endpoint propagates and running 1.2.5 instances refuse to start (or self-rollback) on next launch.

Underlying that user-visible flow, the infrastructure that v1.0 commits to:

- ed25519 keys for the updater manifest, generatable via `carbon signer generate`, with cross-signed rotation via `carbon signer rotate`.
- Per-OS code signing wired into `carbon bundle` via `signCommand` passthrough — Azure Key Vault on Windows, codesign + notarytool on macOS, GPG-detached on Linux.
- Notarization in a separate CI job that polls and staples; not in the same job as the build (which would time out at 60 minutes per `carbon-ideas/bad practises/06§6`).
- Three signature levels per release: internal `.carbon_sig` for runtime tamper detection, OS code signature for install-time verification, updater manifest signature for download-time verification.
- A/B partition layout in the install directory; the running version and the staged version coexist; the updater swaps via `MoveFileEx` on Windows, `NSFileCoordinator` on macOS, and `execve` self-replacement on Linux AppImage.
- Crash-counted auto-rollback: if the first N launches of a new version crash before reaching the first frame, refuse to start that version on launch N+1 and roll back to the previous A/B slot.
- Stop-list at a well-known URL the kernel checks on first launch per session; a yanked version gets refused remotely without requiring an update.
- Stable + beta channels at distinct manifest URLs; clients pin a channel and only see manifests for that channel.
- `--rollout N` percentage gating in the published manifest; clients hash a stable installation-id with the version to decide whether their bucket gets the new version.
- Reproducible builds: two builds of the same commit on different machines produce bit-identical artifacts modulo signatures. `rust-toolchain.toml` pinning, `--remap-path-prefix`, deterministic timestamps.
- Symbol server keyed by build ID; dSYM/PDB uploaded automatically as a `carbon publish app` step. Crash reports symbolicate against the server.
- cargo-zigbuild for cross-build of the compile step from any host. GUI signing still happens on each target's native host (Linux can't drive Authenticode or notarytool meaningfully).

That's roughly the contour of v1.0. The CHOICE files (`installer-formats.md`, `updater-protocol.md`) determine the boundaries; everything else fills in.

## Open sub-questions

Even before the CHOICE files are settled, there are questions that downstream files raise without answering. They live in the file that raises them, but worth flagging here as the cross-cutting ones:

1. **Where does the published-channel manifest actually live?** S3? Cloudflare R2? GCS? GitHub Releases? Per `01-cli/signer-and-publish.md` the published-destination is configurable, but for the docs site and the kitchen-sink demos, we need a default that works out of the box. Likely S3 or R2; the call is in `channels-and-rollouts.md`.
2. **Do we ship a `carbon-updater` as a separate binary, or embed updater logic into `carbon-mini`?** The argument for separation is the "self-update of the updater" disaster class (`carbon-ideas/features/security/12-update-mechanism.md§Update of the updater`). The argument for embedding is binary-size discipline (every standalone binary is more bytes shipped). We commit to embedded for v1; revisit if it bites us.
3. **What's the minimum supported OS per artifact?** Windows 10? Windows 11? macOS 12? Ubuntu 22.04? The Linux glibc target especially matters — building on Ubuntu 24.04 produces binaries that segfault on RHEL 8. This pins to `cross-compilation.md`'s discussion.
4. **Per-app vs framework-wide signing keys?** Each app developer has their own ed25519 keypair for their app's updater. But carbon-native itself ships kernels and CLI binaries that also need updating. The framework's keys and the app developer's keys are separate. Where do framework keys live? Probably in a documented well-known location plus a transparency log entry; out of scope for v1.
5. **Delta updates: in or out for v1?** bsdiff/zstd patches per `carbon-ideas/features/architecture/15§D-141` reduce update download size from 5–50 MB to 1–5 MB. For carbon-native's small kernel and bytecode bundles, full replace might be small enough that deltas aren't worth the server-side complexity. Likely out for v1; revisit at v2 if real-world update sizes warrant.
