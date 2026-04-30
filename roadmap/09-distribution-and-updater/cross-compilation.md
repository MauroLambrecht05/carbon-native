# Cross-compilation

This is a feature brief, not a CHOICE. The shape is settled by the archive's DIST-3 commitment (`_archive/00-triage-synthesis.md§5.F`) and by the load-bearing distinction in `01-cli/language-choice.md`: **`zig cc` is a toolchain dependency, not a host language for carbon code.** The CLI itself is not in Zig (per the Option A / Option D recommendation in `language-choice.md`); Zig appears only as a tool the build pipeline shells out to when cross-compiling carbon-mini and plugins from one host to another. That distinction is the whole frame for this file. Keep it straight, and cross-compilation is a small clean addition to the build pipeline; lose it, and you're suddenly writing CLI code in Zig and paying the contributor-pool tax `language-choice.md` rejected.

The summary up front: **`cargo-zigbuild` integrated into the CLI's build pipeline, `zig` added to `carbon doctor` toolchain detection, cross-target compilation in CI from one Linux runner to all three OSes, GUI signing still per-OS native host because Authenticode / codesign / notarytool require their respective platforms to drive them.** That last clause is the operational consequence: cross-compilation reduces the build matrix to one Linux runner; the signing matrix still fans out across Windows + macOS + Linux runners. CI matrix size goes from 3 machines × N builds to 1 machine × N builds + 3 machines × signing-only steps, which is the largest CI cost reducer in the distribution epic per the archive (DIST-3 effort: S, 1 week, P1).

## Why cross-compile at all

The naive question: why does the build matrix matter? Why not just have one CI job per OS that builds + signs + publishes its own artifacts?

The answer is matrix multiplication. Carbon-native at v1 has three OSes (Windows, macOS, Linux) × two architectures per OS (x86_64 and aarch64 in increasing cases) × multiple bundle formats (NSIS + MSI on Windows, `.app`+`.dmg` on macOS, AppImage + `.deb` on Linux). That's roughly 12 distinct artifacts per release. If every CI job builds from scratch on its native host, you have 12 build steps each taking 5–15 minutes, plus the time to set up each runner's environment (apt-get on Linux, Visual Studio build tools on Windows, Xcode Command Line Tools on macOS). The CI bill scales with the runner-minutes; for a small project on GitHub Actions' free tier, this is the difference between "release publishes in 20 minutes" and "release publishes in 90 minutes." For a paid tier, it's a real money number.

Worse, the per-OS runner setup is the brittle part. Each OS runner image changes. macOS runners are scarce and expensive (~10× the cost per minute of Linux). Windows runners have their own auth-token frustrations with the Windows SDK. Each runner has its own toolchain version drift to manage. Per `bad practises/06§14`, the per-OS runner *also* has to match the produced binary's compatibility target — building on Ubuntu 24.04 produces a binary that segfaults on RHEL 8 (different glibc); the build runner's environment effectively sets the binary's compat floor.

Cross-compilation collapses the build matrix. One Linux runner, with `cargo-zigbuild` installed, can produce a Windows binary, a macOS binary, and a Linux binary from the same source tree in a single `cargo zigbuild --target <triple>` invocation. The runner setup is just "Linux + Rust toolchain + Zig"; everything else is configuration. CI fan-out is to the *signing* runners, not the build runners — and signing is fast (seconds per artifact), so the per-OS signing-runner footprint is minimal compared to per-OS building.

This is the path Tauri followed eventually; the tooling that makes it work (`cargo-zigbuild`) is mature; the operational shape is well-trodden. The archive (DIST-3, `_archive/00-triage-synthesis.md§5.F`) commits to it as the largest CI-cost reducer in v1.

## What `zig cc` is and why we use it

`zig cc` is a frontend to Zig's bundled clang+llvm that ships with every Zig release. Despite the name, it's not a Zig-specific tool — it's a clang invocation with a critical extra capability: **Zig ships pre-built libcs for every major OS / glibc-version / architecture combination, and `zig cc` knows how to link against them based on the target triple.**

That's the load-bearing property. Cross-compiling C code to Linux x86_64 requires linking against a libc; the libc has to match the target's runtime libc (glibc 2.17 for RHEL 7, glibc 2.31 for Ubuntu 20.04, etc.). Without `zig cc`, you have to manage these libc bundles yourself — set up a sysroot per target, configure the linker with the right `-rpath` and `-L` paths, deal with the version skew. With `zig cc`, you say `--target=x86_64-linux-gnu.2.17` and Zig handles the libc selection.

For Rust code, this matters because Rust's stdlib calls into libc for syscalls, file I/O, threading. The stdlib needs a libc to link against; `cargo-zigbuild` is the integration that hands `zig cc` to Cargo as the C compiler / linker for cross-target builds. The result is "cross-compile Rust from Linux to Windows / macOS / Linux-with-old-glibc, with libc handling magicked away by Zig."

This is what Bun, Roc, and several other production projects use. Karl Seguin's "Cross compiling Rust from Mac to Linux" walkthrough is the canonical writeup; the `cargo-zigbuild` GitHub README plus the Zig Show HN post about cross-compilation are the deeper references. The mechanism has been stable for several years; we adopt it without inventing anything.

What `zig cc` does *not* do: it doesn't help with linking against platform-specific frameworks. macOS code that uses Cocoa / AppKit / Metal needs Apple's framework libraries, which Zig doesn't ship; you need an Xcode SDK on disk. Windows code that uses Win32 APIs needs the Windows SDK. For the C-toolchain layer, Zig is sufficient; for OS-framework-touching code, you still need the platform SDK.

Carbon-native sidesteps most of this because the platform-framework code lives in plugins, and plugins on each OS are built on that OS's native runner. The kernel itself (carbon-mini) is mostly platform-agnostic Rust + C — it touches the native windowing layer via narrow OS APIs that Zig+the open-sourced platform-SDK headers can stub. So we cross-build the kernel from Linux; we *also* build it natively on macOS and Windows for verification; the production artifact is whichever one passes verification (typically the cross-built one once the cross-build is proven).

## `cargo-zigbuild` integration

`cargo-zigbuild` is a Cargo subcommand that wraps `cargo build` with `zig cc` configured as the C compiler and linker. Installation is `cargo install --locked cargo-zigbuild`. Usage:

```
cargo zigbuild --target x86_64-pc-windows-gnu --release
cargo zigbuild --target aarch64-apple-darwin --release
cargo zigbuild --target x86_64-unknown-linux-gnu.2.17 --release
```

The third invocation is the load-bearing one for Linux compatibility: it produces a binary that links against glibc 2.17, which works on RHEL 7+, Ubuntu 14.04+, and the long tail of older Linux distros. Per `bad practises/06§14`, this is the right pattern — target the oldest glibc you support, don't accidentally pin to whatever the build host happens to have. Without `zig cc`, this is a manual sysroot-juggling exercise; with it, it's a target-triple suffix.

For carbon-native, the build pipeline integrates `cargo-zigbuild` as the path for `--target <triple>` invocations:

```
carbon build --target x86_64-pc-windows-msvc
  → internally: cargo zigbuild --target x86_64-pc-windows-gnu (or msvc, depending)
  → produces dist/x86_64-pc-windows-msvc/carbon-mini.exe

carbon build --target aarch64-apple-darwin
  → internally: cargo zigbuild --target aarch64-apple-darwin
  → produces dist/aarch64-apple-darwin/carbon-mini

carbon build --target x86_64-unknown-linux-gnu
  → internally: cargo zigbuild --target x86_64-unknown-linux-gnu.2.17
  → produces dist/x86_64-unknown-linux-gnu/carbon-mini
```

The `.2.17` glibc-version suffix on Linux is set by the framework's `[build] linux_glibc_floor = "2.17"` config in `carbon.toml`, defaulting to 2.28 (Ubuntu 20.04 / RHEL 8 floor) which covers the median modern Linux audience. Developers shipping to older Linux explicitly opt into older glibc; developers shipping only to recent distros can leave the default and ignore.

The Windows target choice — `x86_64-pc-windows-gnu` vs `x86_64-pc-windows-msvc` — has a sub-question. The `gnu` variant uses MinGW-w64 and links against `mingwex` for libc-shaped functions; the `msvc` variant links against Microsoft's UCRT. For most code, `gnu` works and `cargo-zigbuild` supports it out of the box; for code that links against MSVC-specific libraries or that wants Windows-debug-info in PDB format, `msvc` is required. Per the archive, we use `gnu` for the carbon-mini kernel (cleaner cross-compile path) but `msvc` may be needed for some plugin work (and is achievable by running the build on a Windows host); the exact split is in `installer-formats.md`'s downstream consequence.

## CI matrix consequences

The cross-compile capability changes the CI shape from "fan-out per OS for everything" to "fan-out per OS for signing only."

**Before (no cross-compile):**

```
build-windows-x86_64    [Windows runner, ~10 min]
build-windows-aarch64   [Windows runner, ~10 min]
build-macos-x86_64      [macOS runner, ~15 min, expensive]
build-macos-aarch64     [macOS runner, ~15 min, expensive]
build-linux-x86_64      [Linux runner, ~10 min]
build-linux-aarch64     [Linux runner ARM, ~15 min]
sign-windows-...        [Windows runner, ~2 min]
sign-macos-...          [macOS runner, ~30 min including notarization wait]
sign-linux-...          [Linux runner, ~2 min]
```

Total: 6 build runners + 3 sign runners, 4 of which are expensive (macOS) or scarce (Windows ARM). End-to-end wall time ~30–45 min serial; parallel CI gets it to ~15 min but uses lots of runner-minutes.

**After (with cargo-zigbuild):**

```
build-all-targets       [Linux runner, ~25 min — builds all 6 targets]
sign-windows-...        [Windows runner, ~2 min]
sign-macos-...          [macOS runner, ~30 min including notarization wait]
sign-linux-...          [Linux runner, ~2 min]
```

Total: 1 build runner + 3 sign runners. The build runner is the cheap kind (Linux). The signing runners run for a few minutes each (signing is fast — notarization is the long pole on macOS). Wall time roughly the same end-to-end (notarization dominates), but runner-minutes consumed drops by ~70%, the macOS runner usage drops to "signing + notarization only" (no compile time on macOS), and the matrix is dramatically simpler.

This matters operationally: a smaller CI matrix is a more reliable CI matrix. Each OS-specific runner is a place where a flaky environment, a toolchain update, or a transient network issue can fail the build. Concentrating compilation on one runner reduces the surface area where these failures happen. The signing runners are minimal (no compilation toolchain, just signing tools) and therefore stable.

The tradeoff: the cross-built artifact is, in principle, less platform-native than a natively-built one. In practice, `cargo-zigbuild` produces binaries that pass all the same validation (`signtool verify`, `codesign --verify --strict`, `ldd` checks on Linux) as native builds. The cross-built binaries have been used in production by other projects (Bun, parts of the Rust ecosystem); they're not a science experiment.

The verification practice for this is **dual-build the canary release**: when a new toolchain or new target is introduced, build the same artifact on both a cross-host and a native-host, run `diffoscope` or hash comparison, manually verify the differences (typically only embedded build paths and timestamps, addressed by `reproducible-builds.md`'s discipline). If the cross-built artifact deviates from native in unexpected ways, fall back to native until the deviation is understood. This is a once-per-toolchain-bump cost, not per-release.

## The hard limit: GUI signing must happen on each target's native host

This is the load-bearing operational fact in this file, and the one that distinguishes "cross-compilation" from "cross-distribution." Compilation can fan in to one Linux runner; signing cannot.

**Why.** Each platform's signing infrastructure requires the platform's native tools, which require the platform's native OS to drive:

- **Windows Authenticode**: `signtool.exe` is Windows-only. The cloud-HSM tools (`AzureSignTool`, `smctl sign`, etc.) are typically Windows-only or have macOS/Linux ports of varying maturity. EV certs on USB tokens require Windows kernel drivers (the smartcard subsystem). Even `osslsigncode` (the cross-platform Authenticode signer) requires a Windows-shaped cert chain and is brittle on edge cases. The robust path is "sign Windows artifacts on a Windows runner."
- **macOS codesign + notarization**: `codesign` and `xcrun notarytool` and `xcrun stapler` are all in Xcode Command Line Tools, which only run on macOS. There is no cross-platform equivalent — Apple does not ship `codesign` for Linux. Notarization specifically requires submitting to Apple's notary service via `notarytool`, which must run on macOS to work correctly.
- **Linux GPG**: `gpg --detach-sign` runs anywhere (including Windows / macOS), so the Linux signing step is the one that's actually portable. But the apt-repository signing step (signing the `Release` file) is conventionally done with `reprepro` or `aptly`, which are Linux-shaped.

The consequence: even with cross-compilation collapsing the build matrix to one Linux runner, the signing steps fan back out across Windows + macOS + Linux runners. The CI flow:

```
1. Linux runner: cargo zigbuild --target <each> for all 6 targets
   → emits unsigned artifacts as CI artifacts
2. Windows runner: pulls Windows artifacts, runs signCommand (signtool / AzureSignTool)
   → emits signed Windows artifacts
3. macOS runner: pulls macOS artifacts, runs codesign + submits to notarytool
   → emits codesigned-but-not-yet-stapled artifacts
4. macOS runner (separate job, longer timeout): waits for notarization, runs stapler
   → emits stapled artifacts
5. Linux runner: pulls Linux artifacts, runs gpg --detach-sign (opt-in)
   → emits Linux artifacts with detached sigs
6. Linux runner: collects all signed artifacts, runs carbon publish app
   → uploads, generates manifest, signs manifest, atomically updates channel
```

This is six steps spanning three OS-types of runner. The "Linux runner" in step 6 doesn't need much — it's a publish job; lightweight Linux container. The signing runners are minimal (no compile toolchain).

What this means for projects without macOS / Windows in CI: **you can't ship to those platforms.** Per `bad practises/06§1`, "ship a 'build for all platforms' command that silently produces unsigned artifacts on the wrong host" is a top anti-pattern. Carbon-native takes the strict posture: `carbon publish app` refuses to upload unsigned artifacts (per `code-signing-cloud-hsm.md`). Cross-compilation gives you the *binaries* from one host; it doesn't give you the signatures. Those still cost you a runner per OS.

For developers who are okay with manual signing (e.g., shipping to Windows but signing on a personal Windows laptop after the CI build), the workflow is "CI cross-builds, downloads the artifact, signs locally, uploads to release channel manually." That's clunky but possible. For production, native signing runners in CI are the right answer.

## `carbon doctor` toolchain detection

Per `01-cli/doctor-and-diagnostics.md` (per the broader CLI epic) and the archive's DIST-3 deliverables, `carbon doctor` adds detection for `zig` and `cargo-zigbuild`:

```
carbon doctor

  Rust toolchain
    rustc 1.84.1                                 ✓ (pinned in rust-toolchain.toml)
    cargo 1.84.1                                 ✓
  Cross-compile toolchain
    zig 0.13.0                                   ✓
    cargo-zigbuild 0.18.4                        ✓
  Bundle toolchain
    wix 5.0.2                                    ✓
    makensis 3.10                                ✓
    appimagetool ...                             missing — install via <URL>
  Code signing toolchain
    signtool                                     missing — Windows only
    codesign                                     missing — macOS only
    gpg 2.4.4                                    ✓
```

The `doctor` output groups by purpose. Missing tools print install URLs (per `bad practises/06§2`, never auto-download). Missing-but-not-required-on-this-OS tools (e.g., `signtool` on a Linux developer's machine) are not flagged red — they're just listed as not-this-OS.

The `zig` and `cargo-zigbuild` detection is by version-check (`zig version` and `cargo-zigbuild --version`). If they're missing, the developer is pointed at the Zig install URL (`https://ziglang.org/download/`) and the cargo install command (`cargo install --locked cargo-zigbuild`). We don't bundle Zig with the carbon-native CLI; it's a system dependency.

The Zig version we test against is pinned per release. Zig is pre-1.0 with real ABI churn; pinning to a specific version (e.g., 0.13.0) is mandatory. The `rust-toolchain.toml` pins rustc; we need a parallel mechanism for Zig — currently `carbon.toml [toolchain] zig = "0.13.0"` is the proposed shape. `carbon doctor` checks the installed Zig matches.

## What about non-Rust plugins?

Plugins built in C, C++, or Zig itself follow the same `cargo-zigbuild` pattern (or a non-Cargo equivalent that uses `zig cc` directly): the C/C++ plugin's CMake or Make build is configured to use `zig cc` as the C compiler, which gives it the same cross-compile capability. Per `03-plugin-system/distribution-format.md`, plugins ship per-platform; cross-compilation lets a plugin author target all platforms from one host the same way the kernel does.

For plugins built in Rust against the carbon-mini ABI (the typical case per `03-plugin-system/`), `cargo-zigbuild` is the same path. The plugin's `cargo zigbuild --target <triple>` produces the per-target dylib/dll/so; the plugin's signed-tar bundle (per the plugin distribution format) wraps those.

What we don't try to do: cross-compile *plugins that use platform-native windowing or Metal/D3D/Vulkan*. Those require platform SDKs (Apple's frameworks, Microsoft's DirectX, Vulkan loaders). For those plugins, building on the native OS is the path; cross-compilation is the optimization for the kernel and for plugins that don't reach into platform GUIs.

## Cross-references

- **`01-cli/language-choice.md`**: rejects writing the CLI in Zig but accepts `zig cc` as a cross-compiler toolchain dependency. That distinction is the whole frame for this file. Read it together with this one.
- **`01-cli/doctor-and-diagnostics.md`**: where `carbon doctor` adds the Zig / cargo-zigbuild detection.
- **`code-signing-cloud-hsm.md`**: the per-OS signing pipeline that fans out across Windows + macOS + Linux runners regardless of cross-compile capability. The "GUI signing must happen on native host" constraint lives here at the operational level; this file restates it from the cross-compile perspective.
- **`installer-formats.md`**: which formats need which native runners. NSIS / MSI need a Windows runner for `signtool`; `.app`/`.dmg` need a macOS runner for `codesign`+notarytool; AppImage / `.deb` can be cross-built and signed from anywhere.
- **`reproducible-builds.md`**: the pinning and remap-path-prefix discipline composes with cross-compilation. A reproducibly-built artifact from a cross-compile should match (modulo signatures) a reproducibly-built artifact from a native build.
- **`03-plugin-system/distribution-format.md`**: plugins use the same cross-compile machinery for non-platform-GUI code; platform-GUI plugins require native runners.
- **`05-build-pipeline/`**: the build-cache layer; cross-compilation is one input dimension to the cache key (target triple); cache hits are per-target.

## What carbon-native does and does not commit to

**Commits to:** `cargo-zigbuild` integration in `carbon build --target <triple>`; Zig pinned per release in `carbon.toml [toolchain] zig`; `carbon doctor` detection of `zig` and `cargo-zigbuild`; Linux-runner cross-build to all targets in CI; per-OS signing runners for the platforms that require native tools (Windows for Authenticode, macOS for codesign+notarytool); dual-build verification at toolchain bumps to confirm cross-built and native-built binaries are functionally equivalent; Linux glibc-version targeting via `cargo-zigbuild`'s target-triple suffix.

**Explicitly does not commit to:** writing carbon-native CLI code in Zig (per `01-cli/language-choice.md`, that's rejected); cross-compiling on the developer's laptop by default (the local `carbon build` defaults to native; cross-compile is opt-in via `--target` or via CI configuration); cross-signing (signing artifacts from a non-native host); auto-installing Zig (`doctor` reports missing, prints URL); building plugins that touch platform GUI from cross-hosts (those go on native runners); supporting glibc-versioned cross-build for non-Linux targets (Zig's libc support is strongest for Linux; macOS / Windows libc handling is whatever the platform SDK provides).

## Open sub-questions

1. **Which Zig version to pin?** Today the proposal is 0.13.0. Zig 0.14 is on the horizon and may have ABI changes. The pinning strategy should be "track Zig's release notes per major-bump and verify cross-compile output stability before adopting the new version." A floating "latest" is unacceptable given Zig's pre-1.0 status.
2. **MinGW vs MSVC for Windows targets.** Today the recommendation is MinGW (`x86_64-pc-windows-gnu`) for the cross-compile path because `cargo-zigbuild` supports it cleanly. MSVC (`x86_64-pc-windows-msvc`) requires either running on a Windows host or using `xwin` to download Microsoft's CRT headers and libs (a redistribution-license complexity). The clean call: MinGW for cross-built artifacts; MSVC for code that requires it (some plugin work) on a Windows runner.
3. **macOS framework dependencies in the kernel.** The kernel's window management touches Cocoa / AppKit on macOS. Is the cross-compile path with stub headers (open-source `MacOSX.sdk` mirrors) reliable, or do we always native-build for macOS? Lean: native-build for macOS at v1, cross-compile is a v1.5 optimization once the stub-header path is verified stable.
4. **Linux glibc floor: 2.28 default or older?** Today the doc proposes 2.28 (Ubuntu 20.04 / RHEL 8). Some users want RHEL 7 (glibc 2.17), some want RHEL 9 (glibc 2.34). Lean: default 2.28, configurable per-app via `carbon.toml [build] linux_glibc_floor`. Document the cost of older floors (more legacy users covered, but less ability to use modern libc features).
5. **Static vs dynamic linking on Linux.** With `cargo-zigbuild` we can target `x86_64-unknown-linux-musl` for fully static binaries that work on any Linux including Alpine. The tradeoff: musl's malloc is slower than glibc's, some crates have musl-incompat behaviour. Lean: glibc default (per the .2.28 suffix), musl as opt-in for embedded / Alpine deployments.
6. **CI setup time for the Zig install on the runner.** Zig is ~50 MB to download per CI run; cached, this is fine; on a cold runner it's 30+ seconds. Worth pre-caching in a custom CI base image. Operational, not architectural.
