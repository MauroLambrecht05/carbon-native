# `carbon doctor` and `carbon info`

These two verbs sit together because they share a job: tell the developer about their environment. `info` is the cheap-and-quick version (run on demand, paste into a bug report). `doctor` is the thorough version (run when something's broken, fix the broken thing). Together they're the layer between "the developer's machine has a problem" and "the developer files a github issue saying carbon-native doesn't work."

This file describes what each verb checks, what it prints, and the strict no-auto-download rule that distinguishes them from the same verbs in other frameworks.

## `carbon info`

`carbon info` prints a structured snapshot of the environment, suitable for pasting into a bug report. It does not modify anything. It does not download anything. It does not phone home. It runs in under 200 ms.

Output (with `--json`, this is the actual schema; without `--json`, it's a human-readable variant):

```json
{
  "carbon": {
    "version": "0.5.0",
    "abi_version": 1,
    "build": "release",
    "build_date": "2026-04-29",
    "git_commit": "f5aba2f"
  },
  "host": {
    "os": "Windows 11 Pro 10.0.26200",
    "arch": "x86_64",
    "cpus": 8,
    "memory_gb": 16
  },
  "toolchains": {
    "cargo": "1.78.0",
    "node": null,
    "bun": "1.1.7",
    "zig": "0.13.0",
    "pnpm": "9.1.4"
  },
  "code_signing": {
    "macos_developer_id": null,
    "windows_signtool": "10.0.22621.0",
    "linux_gpg": "2.4.0"
  },
  "project": {
    "name": "my-app",
    "carbon_version": "^0.5.0",
    "plugins": [
      { "name": "carbon-clipboard", "version": "1.2.0", "abi": 1 },
      { "name": "carbon-image", "version": "0.4.1", "abi": 1 }
    ],
    "capabilities_declared": ["clipboard.read", "fs.read"],
    "capabilities_granted": ["clipboard.read", "fs.read"]
  }
}
```

The point is that someone filing a bug can copy-paste this into the issue, and you have everything you need to know about their environment without asking 15 follow-up questions.

The "I'm running outside a project" case (no `carbon.toml` nearby): the `project` section is omitted; everything else still works.

## `carbon doctor`

`carbon doctor` runs every sanity check the framework knows about and reports the result. It exits non-zero on any FAIL, zero on PASS-with-warnings, zero on all-PASS. CI pipelines use `doctor` as a gate before building. Local developers use it when something's broken.

Each check has a name, a status (PASS / WARN / FAIL / SKIP), a one-line summary, and a longer "what to do" remediation if WARN or FAIL.

Categories of check:

### Toolchain checks

- Cargo present and at least version X. (Required.)
- Bun present and at least version X. (Required if language-choice.md lands on a Bun-using option.)
- Node present (optional — only required if Bun isn't, depending on language choice).
- pnpm or npm present. (Required for plugin authoring.)
- zig present. (Optional — required only if cross-compilation is enabled in `carbon.toml [build] cross_compile = true`.)
- Per-OS: WiX 4 / 5 (Windows MSI), NSIS (Windows installer), appimagetool (Linux AppImage), `dpkg-deb` (Linux .deb), `hdiutil` (macOS .dmg). Required for `carbon bundle` to produce that format.

### Code-signing / notarization checks

- Apple Developer ID certificate installed and valid (macOS).
- macOS notarization credentials configured (`xcrun notarytool` profile).
- Windows code-signing certificate installed OR `signCommand` configured (cloud HSM path).
- Linux GPG key configured for signed releases.
- Updater key (`carbon signer`'s ed25519 keypair) exists and is encrypted.

### Project-level checks (only run inside a project)

- `carbon.toml` is valid against the schema.
- Plugin lockfile (`carbon-plugins.lock`) is consistent with `carbon.toml` declared plugins.
- Capability lockfile (`carbon.permissions.lock`) is up-to-date with the source's `@needs` annotations. **This is the carbon-specific check that doesn't exist in other frameworks** — see `04-security-and-capabilities/permission-lockfile.md`.
- Plugin ABI versions are compatible with the carbon kernel version in use.
- Bundle compiles (smoke test — does `carbon build` even succeed?). Optional, gated by `--build-check` because it's the slowest check.

### Environment checks

- A working filesystem (read+write to a temp dir succeeds).
- A working network (resolve and reach a known host — but only if `--network-check` is passed, because some CI environments are airgapped on purpose).
- The project directory is not on a network mount or path with non-ASCII characters that historically break Rust toolchains on Windows.

## The strict no-auto-download rule

This is the design rule that separates `carbon doctor` from frameworks where the doctor secretly tries to install missing tools.

**`carbon doctor` never downloads anything. Ever.** If a toolchain is missing, doctor prints a FAIL with the URL where the user can install it. It does not silently `wget | bash`, does not silently invoke a package manager, does not silently mutate the user's `$PATH`. The doctor report is purely informational and read-only.

The reasoning, from the source material's repeated experience with Tauri's auto-download patterns:

1. **Auto-downloading toolchains at first build is malware behaviour.** Even when it's well-intentioned, it surprises the user and triggers EDR / antivirus alerts. Corporate environments with allowlists block it. Reproducible builds break.
2. **The user did not consent to a network call.** `carbon doctor` is a diagnostic; running a diagnostic should not have side effects.
3. **The error message is the value.** "Cargo not found. Install at https://rustup.rs/" is more useful than "downloading rustup..." because the user learns they're missing cargo and where to get it from a trustworthy source.

The exception to this rule is `cache prefetch` (a separate command, not implied by `doctor`), which is the explicit opt-in for "yes please, download everything you'd need ahead of time." That's the user-consented path.

## What `doctor` does NOT do

- **Does not modify any system state.** Read-only. No `chmod`, no PATH manipulation, no certificate trust modification.
- **Does not require admin/root privileges.** A user without admin should be able to run `doctor` and get a useful report.
- **Does not check for "the latest version" of carbon-native and prompt to upgrade.** Version-checking is the package manager's job. We're not doing that.
- **Does not run during `carbon build`.** Build doesn't depend on doctor having passed. If the build is going to fail because of a missing toolchain, the build fails with a clear error pointing at `doctor`.

## What `doctor` DOES do (the strong commitments)

- **Always exits with a status code.** Zero = good. Non-zero = something's wrong. CI relies on this.
- **Always prints a human-readable summary at the end** ("3 checks passed, 1 warning, 1 failure"). Even with `--json`, the human summary goes to stderr.
- **Each FAIL links to a remediation page.** That page is on the docs site at `/docs/troubleshooting/<check-name>` and contains: what the check is, why it failed, how to fix it, what platform it applies to. The links are stable URLs that don't 404 even if the docs reorg later.
- **Runs in under 5 seconds in the typical case.** A fast doctor is run often. A slow doctor is avoided.

## Suggested check ordering

Doctor runs checks in this order, and stops on the first FAIL by default (with `--all` to keep going):

1. Toolchain presence (fast, cheap, fails everything if broken).
2. `carbon.toml` validity (fast, project-specific).
3. Plugin lockfile + ABI consistency (medium-fast).
4. Capability lockfile up-to-date (medium-fast, requires source scan).
5. Code-signing/notarization config (medium, can hit network for cert validation).
6. Optional `--build-check` smoke test (slowest, only on demand).

Stop-on-first-fail is the right default because the typical case is "one thing's broken; don't waste time checking the rest." `--all` is for diagnostics where you want the full picture even if early checks fail.

## How `doctor` integrates with CI

The intended flow:

```yaml
# .github/workflows/build.yml
- run: carbon doctor
- run: carbon build
- run: carbon bundle
```

CI runners run `doctor` first; if anything's missing, the build fails fast with a clear message rather than hitting an obscure error 10 minutes into the build. The `doctor` failure mode is "FAIL: NSIS not found. Install via `choco install nsis` or download from https://nsis.sourceforge.io/."

## What this looks like polished vs unpolished

Unpolished `doctor` (what most frameworks ship): "ERROR: cargo: command not found." That's useful but not enough.

Polished `doctor` (the v1.0 target):

```
✓ Cargo 1.78.0 (rustup)
✓ Bun 1.1.7
✓ pnpm 9.1.4
⚠ zig not found
  Optional. Required only when [build] cross_compile = true in carbon.toml.
  Install: https://ziglang.org/download/
✓ macOS Developer ID certificate (XX-redacted-XX)
✗ macOS notarization credentials not configured
  carbon publish requires notarization to upload signed releases to macOS users.
  Set up: https://docs.carbon.example.com/troubleshooting/notarization
✓ carbon.toml valid
✓ Plugin lockfile consistent
⚠ carbon.permissions.lock has drift
  Source declares fs.read but lockfile has fs.read + fs.write.
  Run: carbon plugin sync to update.

7 checks passed, 2 warnings, 1 failure.
Run with --all to see all checks regardless of failure.
```

This is the v1.0 polish bar. Three failure messages, each useful, each linked.

## What's deferred to v1.1+

- **`doctor --fix`**: a flag that says "yes, you have my consent to install missing things." Some users want this. Some users find it terrifying. Defer to v1.1; ship without it in v1.0 to keep the no-auto-download rule absolute.
- **Per-plugin doctor checks**: the plugin can register its own doctor check ("does my native dependency exist?"). Useful but requires `03-plugin-system/` work to surface plugin-side hooks.
- **`doctor --benchmark`**: runs a small perf test ("can you hit 60 fps on a synthetic scene?"). Belongs in `16-performance-baselines/` more than the CLI; defer.
- **`doctor` as a TUI**: an interactive checklist that lets you select what to fix. Pretty but not necessary. Defer indefinitely.

## Open sub-question

The biggest open sub-question: **does `info` show installed plugins (cached locally) or only declared plugins (in the lockfile)?**

Showing installed plugins helps debug "why is this old version still loading?" Showing declared plugins helps debug "what does the project want?". Probably both, with clear labelling. Nail down before shipping.
