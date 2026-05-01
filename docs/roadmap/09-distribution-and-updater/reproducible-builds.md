# Reproducible builds and symbol upload

This is a feature brief, not a CHOICE. The shape is settled by the archive's DIST-2 commitment (`_archive/00-triage-synthesis.md§5.F`), endorsed by `carbon-ideas/bad practises/06§12` ("no reproducible builds" as a top distribution anti-pattern), and detailed cryptographically in `carbon-ideas/features/security/04-supply-chain.md`. Both source files land on the same answer; this brief writes down what that answer means in carbon-native's specific context, what the operational practice looks like, and where the failure modes are.

The summary up front: **two builds of the same commit, on different machines, by different developers, must produce bit-identical artifacts modulo signatures.** That property is the load-bearing one. Without it, every other piece of distribution-and-update infrastructure is theatre — you can sign artifacts, ship them, get crashes from production, and still have no way to symbolicate the crash because the binary in the user's possession isn't the binary you can rebuild today. With it, crash dumps symbolicate cleanly against a build-id-keyed symbol server, supply-chain attacks become detectable (a verifier rebuilds the published commit and compares hashes), and SBOM emission has something honest to attest to.

The discipline that produces reproducibility: pinned toolchain via `rust-toolchain.toml`, path-prefix remapping via `--remap-path-prefix`, deterministic timestamps via `SOURCE_DATE_EPOCH`, vendored dependencies for sensitive crates so a private mirror can't inject, debug-info stripped from the release binary and uploaded to a build-id-keyed symbol server. The supplementary supply-chain hygiene that pairs with it: `cargo-cyclonedx` SBOM per release, `cargo-deny` and `cargo-audit` and `cargo-vet` in CI, `pnpm install --frozen-lockfile` plus `ignore-scripts=true` for npm, network-restricted CI runners during `build.rs` execution. None of this exists today; it's all v1.0 work, and per the archive it's a 3-week M effort to land the core, with ongoing operational cost for the audit-pool subscription.

## Why reproducibility is non-optional

Carbon-native ships a kernel binary (`carbon-mini`) plus plugin DLLs plus a bytecode bundle, signed and notarized, to users on three OSes. The user runs the binary; sometime later, the binary crashes; the crash report (per `09-distribution-and-updater/` cross-references with DIST-5) contains a minidump or a Mach-O / ELF / PE stack trace with raw addresses. To debug the crash, the developer needs to map those raw addresses back to source: function names, line numbers, file paths. That mapping requires the debug-info file (dSYM on macOS, PDB on Windows, DWARF on Linux) corresponding *exactly* to the binary the user is running. If the developer's local rebuild produces a binary with even one byte different — a different timestamp, a different absolute build path embedded, a different symbol hash from the build host — the debug-info file's addresses no longer correspond to the user's binary, and the crash is unsymbolicatable. The user's stack trace is hex addresses with no functions attached, useless.

This is the failure mode `bad practises/06§12` describes: "you ship `myapp v1.2.3`. A user reports a crash. You build `myapp v1.2.3` again to debug. The binary is different (timestamps, build path embedded, `CARGO_PKG_VERSION` differs). Symbols don't match the crashed user's stack trace." The "fix" is to keep every release's debug-info forever — but that only works if the developer remembered to upload it on release day, and only works for builds the developer made themselves; a user's crash from a binary built by a contributor on a different machine becomes a debugging dead-end.

The deeper failure mode is supply-chain: an attacker who compromises a CI runner can produce a malicious binary that's signed by the legitimate key and indistinguishable from a legitimate binary by everything except the source code that produced it. Without reproducibility, "I rebuilt the published commit and compared hashes" is not a possible verification. With reproducibility, it is — and any third party, anywhere, can run the published verification and detect a tampered build. This is the SLSA L3 floor (`carbon-ideas/features/security/04-supply-chain.md§SLSA levels`); below it, the build pipeline is a trust assumption, not a verifiable artifact.

So reproducibility is not "nice to have" — it's a precondition for both crash debugging and supply-chain auditing. Per the archive, it's a P1 v1.0 commitment. It's not P0 only because DIST-1 (signing + ed25519 updater + A/B rollback) is the more urgent distribution unblock; reproducibility lands in the same v1.0 release window with three weeks of focused work.

## The five disciplines that produce reproducibility

Reproducibility is not one feature; it's the absence of every source of build-time non-determinism. The five disciplines, each of which catches a specific class of non-determinism:

### 1. Pinned toolchain via `rust-toolchain.toml`

The Rust compiler embeds version-dependent metadata in compiled binaries: layout hashes, intrinsic implementations, even codegen-unit-naming patterns that depend on rustc version. A 1.84.0 build is not byte-identical to a 1.85.0 build of the same source. Worse, rustc's stdlib changes between releases produce different generated code in transitive consumers — even if your code compiles on both versions, the binaries differ.

The mitigation is `rust-toolchain.toml` at the repo root pinning the exact toolchain:

```toml
[toolchain]
channel = "1.84.1"
components = ["rustc", "cargo", "rustfmt", "clippy", "rust-src"]
profile = "minimal"
```

Every developer's `cargo build` and every CI run uses 1.84.1 specifically. Upgrading the toolchain is a deliberate commit that bumps this file; the version bump is part of the release artifact's identity. CI verifies: if the running rustc differs from the pinned version, the build aborts.

The same discipline applies to the linker (`lld` version on Linux, `link.exe` version on Windows, `ld` version on macOS), the assembler, and the `wasm-bindgen` toolchain if any plugin uses WASM components. Each of those tools embeds version-derived metadata; pinning the version is the only way to keep builds deterministic across upgrades.

### 2. `--remap-path-prefix` to strip absolute paths

By default, rustc embeds the absolute path of every source file into the compiled binary's debug info and into a class of symbol names. A binary built at `/home/yoav/code/carbon-native/` is not identical to a binary built at `C:\Users\mauro\Desktop\Knowledge-Agent\@\@Shell\` even when the source is identical, because every panic location's debug entry references the absolute build path.

The fix is `--remap-path-prefix=<from>=<to>` in `RUSTFLAGS` (or `[build] rustflags = ...` in `.cargo/config.toml`):

```toml
[build]
rustflags = [
  "--remap-path-prefix=/home/yoav/code/carbon-native=/build/carbon-native",
  "--remap-path-prefix=/Users/runner/work/carbon-native/carbon-native=/build/carbon-native",
  "--remap-path-prefix=C:\\Users\\runner\\carbon-native=/build/carbon-native",
]
```

Every build path remaps to a stable virtual path (`/build/carbon-native`); the resulting binary contains no developer-local paths; two developers in different directories produce identical bytes. The debug-info still works because the symbol server (next section) maps build-id to debug-info; the embedded paths are just decorative for `addr2line`-style lookups, and `/build/carbon-native` is the convention.

The Cargo dependency tree also leaks paths: every transitive crate's source files end up as `/Users/x/.cargo/registry/src/index.crates.io-...`. We remap that too:

```toml
"--remap-path-prefix=/Users/yoav/.cargo/registry=/cargo/registry",
```

There's a per-crate `CARGO_MANIFEST_DIR` env var that build scripts sometimes embed in code-generated source; that's a separate gotcha (next section's vendoring helps).

### 3. Deterministic timestamps via `SOURCE_DATE_EPOCH`

Timestamps embedded at build time are a major non-determinism source. Cargo embeds the build timestamp in some symbol metadata; archiver tools (`ar`, `lib.exe`, `tar`) embed creation timestamps in archive headers; some `build.rs` scripts grab `SystemTime::now()` and write it into generated source.

The mitigation, by convention since the Reproducible Builds project adopted it, is the `SOURCE_DATE_EPOCH` environment variable. Tools that respect it use the value as the build timestamp instead of the current wall-clock time. CI sets it to a stable per-commit value (typically the commit's author timestamp):

```bash
export SOURCE_DATE_EPOCH=$(git log -1 --pretty=%ct)
cargo build --release
```

Cargo itself respects `SOURCE_DATE_EPOCH` for the timestamp it embeds. Most archiver tools do. `tar --mtime=@$SOURCE_DATE_EPOCH --sort=name` produces a deterministic tarball regardless of filesystem mtime. `ar` similarly via `AR=ar D` flag (deterministic mode). For Windows, `lib.exe` doesn't natively support deterministic mode; we use `llvm-lib` or post-process with a small tool that zeroes the timestamp field.

The path of least resistance: do all archiving in CI with explicit deterministic flags, and verify per-format that the output is reproducible. Don't trust defaults; many tool defaults still embed wall-clock time despite community awareness.

### 4. Vendored sensitive dependencies

`cargo-vet`, `cargo-deny`, and `cargo-audit` cover dependency hygiene; vendoring covers a deeper threat model. The xz-utils CVE-2024-3094 was a maintainer-level compromise that pushed malicious code through the legitimate distribution channel. Standard package-manager hashing (`Cargo.lock`'s checksum) catches an attacker who modifies the registry's serving infrastructure but not an attacker who is the legitimate maintainer.

The carbon-native answer: **vendor the sensitive dependencies into the repo** so the registry isn't load-bearing for them. Per `_archive/00-triage-synthesis.md§DIST-2` and `carbon-ideas/features/security/04-supply-chain.md`, the sensitive set is:

- **`rustls`** — the TLS implementation used by `reqwest` for fetching update manifests. A compromised TLS impl bypasses every other security layer.
- **`ed25519-dalek`** — the signature verifier used for updater manifests, plugin signatures, and the in-binary `.carbon_sig`. A compromised verifier accepts attacker-controlled signatures.
- **`rquickjs`** — the QuickJS bindings used by carbon-mini for JS execution. A compromised JS runtime is a compromised runtime.
- **`libloading`** — the dynamic-library-loading wrapper used for plugin loading. A compromised loader can `dlopen` arbitrary code instead of the requested plugin.

These four crates plus their transitive deps live in `vendor/` in the carbon-native source repo. Cargo's `[source.crates-io] replace-with = "vendored-sources"` config redirects to the vendored copies during build. A malicious version 0.5.4 of `ed25519-dalek` published to crates.io has no path to a carbon-native build because we don't fetch from crates.io for those crates; we fetch from our own repo.

The cost: vendored deps inflate the repo by tens of megabytes (the trees are small relative to npm but non-zero); refreshing them is an explicit human-reviewed operation rather than an automatic dependency bump; the security benefit is bounded by how carefully the human reviews the diff at refresh time.

The non-sensitive deps (everything else: `tokio`, `serde`, `clap`, etc.) stay on standard Cargo dependency resolution with `Cargo.lock` checksums. The vendoring discipline is reserved for the security boundary; making it universal would be impractical.

For npm-side deps (the build pipeline's `babel`, `bun`, etc., per `01-cli/language-choice.md`), the parallel discipline is `pnpm` with `frozen-lockfile=true`, the full integrity hash for every entry, and `ignore-scripts=true` to block the postinstall-script attack class (the most common npm supply-chain vector). The few packages whose postinstall scripts are genuinely required get audited individually and explicitly allowlisted. We don't vendor npm deps at v1 — the JS-pipeline crates aren't the security boundary and the operational cost would be substantial.

### 5. Network-restricted CI runners during `build.rs`

`build.rs` scripts run with full filesystem and network access during compilation. A malicious crate's `build.rs` can fetch payloads from a remote server and inject them into the binary, undetectable from the source code in the registry. This is the canonical reason to be paranoid about Cargo dep additions.

The mitigation: CI runners that execute `cargo build` have outbound network restricted to known-required hosts (`crates.io`, the vendored-deps mirror, `static.rust-lang.org` for the toolchain). Everything else is firewalled. A `build.rs` that tries to reach `evil.example.com` fails the build because the network is gone.

This requires a non-default CI runner setup. GitHub Actions doesn't natively offer outbound-firewalled runners; the pattern is either a self-hosted runner with an iptables-shaped allowlist, or a hosted runner inside a network-policy-restricted Kubernetes cluster, or a third-party hardened-runners service like `step-security/harden-runner`. The choice is operational; we document the requirement and let the developer pick the implementation.

The combined effect of vendoring + network-restricted CI: a malicious crate has no path to ship code to users. Even if a vendored dep is later compromised at the source, the next vendoring refresh is a code review that should catch it. Even if a transitive dep on the non-sensitive set is malicious, the network restriction prevents it from reaching for an external payload at build time.

## Symbol upload: dSYM, PDB, DWARF

The reproducibility discipline produces a deterministic binary. The next discipline is *separating the debug info from the release binary* and uploading it to a symbol server keyed by build ID, so production crashes can be symbolicated remotely.

Per `bad practises/06§12`, the right shape:

- **macOS**: build with debug info, run `dsymutil` to produce a `.dSYM` bundle, strip the binary. Ship the stripped binary; upload the `.dSYM` to the symbol server.
- **Windows**: build with `/DEBUG:FULL`, produce a `.pdb` separate from the `.exe`. Ship the `.exe`; upload the `.pdb`.
- **Linux**: build with `-g`, run `objcopy --only-keep-debug` to extract DWARF into a `.debug` file, then `objcopy --strip-debug` on the binary. Ship the stripped binary; upload the `.debug` file.

The "build ID" is what links the stripped binary to its debug-info:

- **macOS**: the LC_UUID load command in the Mach-O header. `dsymutil` writes this into the `.dSYM`; `dsymutil --verify` confirms the link.
- **Windows**: the GUID + Age in the PDB info structure embedded in the `.exe`. The `.pdb` carries the matching GUID + Age.
- **Linux**: `.note.gnu.build-id` ELF section, generated via `--build-id=sha1` linker flag. The stripped binary keeps the section; the `.debug` file is keyed by the same ID.

The symbol server stores the debug-info files in a directory tree keyed by build ID. A crash report from a user's machine carries the binary's build ID; the developer's crash analysis tool fetches the matching debug-info from the symbol server; symbolication proceeds. This is the Microsoft Symbol Server format (`<server>/<filename>/<build-id>/<filename>`) — a de-facto standard for two decades, supported by every Windows debugger, by `lldb`'s remote-symbol fetch, and by `addr2line` with a symbol-server plugin.

For carbon-native at v1, the symbol server is a static-file HTTP server. Could be the same S3 bucket as the release artifacts, with a `symbols/` prefix. Could be Sentry, Backtrace, BugSplat, or a homebrew CDN — `bad practises/06§12` lists the options. The CLI verb is `carbon publish app` extended to upload the debug-info as part of the publish step:

```
carbon publish app
  → builds (with reproducibility flags)
  → strips debug-info, retains build IDs
  → uploads stripped binaries to release URL
  → uploads debug-info to symbol server URL keyed by build ID
  → publishes manifest
```

The release binary the user installs is small (debug-info stripped); the symbol server retains the debug-info indefinitely (it's how a crash from a year-old release is debugged). The symbol server's storage cost grows linearly with releases; for carbon-native at v1 this is bytes per release in the tens-to-hundreds of megabytes range, which is trivial in object storage.

What the symbol server does not contain: source code. Stack traces include file paths and line numbers; the raw source is not in the debug-info, only references to it (the `--remap-path-prefix=/build/carbon-native` is what makes those references portable). A developer debugging a crash has the source locally (it's the commit being debugged); the debug-info plus the local source is sufficient for symbolication.

## SBOM emission via `cargo-cyclonedx`

Per `_archive/00-triage-synthesis.md§DIST-2`, the v1 commitment includes `cargo-cyclonedx` SBOM emission. CycloneDX is a JSON / XML format for software bill of materials; the cyclonedx ecosystem is broader (more tooling) than its competitor SPDX though both formats encode the same information.

The shape: at release time, `cargo-cyclonedx --format json --output-cdx ./dist/sbom.json` walks the dependency tree and emits an SBOM listing every direct and transitive Rust crate with version, license, and source. The SBOM is uploaded alongside the release artifacts. Customers who require SBOM-on-purchase (regulated industries, US federal procurement post-EO 14028) get it from `https://updates.example.com/myapp/1.2.3/sbom.json`.

The npm side is parallel: `pnpm cyclonedx-bom` produces the JS-pipeline SBOM. Two SBOMs per release (Rust + npm) is operational; some customers want them merged into one combined SBOM, which is a separate per-customer concern we don't bake in.

What the SBOM does *not* do: it doesn't validate the dependency tree or attest to its security. It's a list. The validation is `cargo-deny` + `cargo-audit` + `cargo-vet`, run separately in CI:

- **`cargo-deny`**: blocks yanked crates, GPL-incompatible licenses, multiple-versions-of-the-same-crate, banned crates by name. Fails the build at PR time.
- **`cargo-audit`**: checks against the RustSec advisory database. Daily CI run; alert on new advisories matching dep tree.
- **`cargo-vet`**: human-audit-pool subscription. Mozilla and Google maintain a shared audit pool; carbon-native subscribes; new dependencies require either an existing audit entry or a fresh human review. `cargo vet` in CI fails the build if a non-audited crate is added.

Per `carbon-ideas/features/security/04-supply-chain.md§Audit gating`, this is the v1 floor. The cost is reviewer time at PR time; the benefit is that adding a new dep is a deliberate human decision, not a silent transitive pull.

## What reproducibility specifically does NOT solve

Important to be honest about the bounds:

- **Reproducibility doesn't validate the source**. If a malicious commit is merged, the resulting binary is reproducibly malicious. Source review (PR review, `cargo-vet` audit) is the upstream defense.
- **Reproducibility doesn't catch a compromised toolchain**. A compromised `rustc` produces reproducibly-compromised binaries. The mitigation is rustc supply-chain trust, which lives upstream at `static.rust-lang.org`'s signing infrastructure. We pin the version (`rust-toolchain.toml`) to bound the exposure to a specific shipped `rustc`.
- **Reproducibility doesn't detect a compromised CI runner that can lie about its inputs**. SLSA L3 attestation closes this gap (the build attestation is signed by the runner's workload-identity OIDC token, hard to forge); we treat SLSA L3 as a v2 commitment per the archive's prioritisation.
- **Reproducibility doesn't help users who can't verify**. The verification tooling (`reprotest`, `diffoscope`) is non-trivial to run; most users won't. The benefit is structural: a *single* third-party verifier per release is enough to detect a compromise, and the public-source / public-build property means any researcher can become that verifier.

The reproducibility floor is necessary but not sufficient for supply-chain security. It composes with code review, signing, transparency logs, and audit pools.

## Operational shape

What this looks like as ongoing practice:

- **Every PR**: `cargo-deny`, `cargo-audit`, `cargo-vet` run; new deps require audit entry; `--remap-path-prefix` and `SOURCE_DATE_EPOCH` are set in CI's build environment.
- **Every release**: SBOM emitted, debug-info stripped from release binary and uploaded to symbol server keyed by build ID, full release artifacts published with reproducibility metadata.
- **Quarterly**: rebuild a sampled past release on a different runner, compare bytes, publish the report. The verification practice has to actually run; otherwise reproducibility decays from "verified" to "claimed."
- **Per dep refresh**: vendored deps re-pulled; human review of the diff; commit signed by the developer who reviewed.
- **Per toolchain bump**: `rust-toolchain.toml` updated; re-verify reproducibility holds across the bump (occasionally a toolchain change introduces non-determinism that has to be tracked down and patched out).

The total ongoing cost is roughly half a person-day per release for verification + audit + SBOM-emission, plus hours-to-days for the dep-refresh cycle whenever it's run. This is sustainable for a small team; it's not free.

## Cross-references

- **`code-signing-cloud-hsm.md`**: the signing pipeline that operates on the reproducibly-built artifacts. Reproducibility is upstream of signing; we sign deterministic bytes.
- **`updater-protocol.md`**: the manifest format that references reproducibly-built artifacts by SHA-256. Reproducibility makes the SHA-256 a meaningful fingerprint (identical for any rebuild), not a per-build accident.
- **`ab-rollback.md`**: the per-user rollback machinery, which depends on having the previous version's binary around. Reproducibility means the developer can re-derive that binary from source if the artifact is lost.
- **`channels-and-rollouts.md`**: SBOM emission is per-release; reproducibility means a yanked version's identity is verifiable forever.
- **`04-security-and-capabilities/code-signing-strategy.md`**: the in-binary `.carbon_sig` is computed over the reproducibly-built bytes; reproducibility means the signature is stable across rebuilds.
- **`05-build-pipeline/`**: the build cache (whose key is content-hash-derived) depends on reproducibility for cache hits to be meaningful. Without reproducibility, every "rebuild" produces a unique binary and the cache never hits.
- **`16-performance-baselines/`**: CI guards on bundle size and binary size depend on deterministic builds — otherwise size measurements are noisy across rebuilds.

## What carbon-native does and does not commit to

**Commits to:** `rust-toolchain.toml` pinning; `--remap-path-prefix` for build paths and Cargo registry paths; `SOURCE_DATE_EPOCH` set per-commit in CI; vendored `rustls`/`ed25519-dalek`/`rquickjs`/`libloading`; `cargo-cyclonedx` SBOM per release; `cargo-deny` + `cargo-audit` + `cargo-vet` in CI; pnpm `frozen-lockfile=true` + `ignore-scripts=true` for npm deps; debug-info stripped from release binaries and uploaded to symbol server keyed by build ID; quarterly reproducibility verification.

**Explicitly does not commit to:** SLSA L3 attestation infrastructure at v1 (deferred to v2 per archive); Sigstore Rekor transparency log (v2); vendoring all deps (only the security-boundary set); reproducibility for non-Rust artifacts beyond what the JS pipeline naturally provides; running our own audit pool (we subscribe to the Mozilla/Google pool); operating the symbol server as a managed service (it's a static HTTP server in the developer's chosen object storage); auto-symbolicating user crash reports server-side (the developer's crash-analysis tool fetches debug-info; we provide the storage).

## Open sub-questions

1. **Verification cadence.** Quarterly is the doc's commitment. Is monthly worth the cost? Is annual sufficient? The right answer probably depends on release frequency: if releases are weekly, quarterly verification is 12 releases per check, which is too coarse; monthly is better. If releases are quarterly, verification per release is the right cadence. Lean: per-major-release verification plus a quarterly sweep.
2. **Where does the symbol server live?** Same object storage as the release artifacts (S3, R2)? A separate hardened bucket? A third-party crash-reporting service (Sentry, Backtrace)? Lean: same object storage at v1 for simplicity; revisit if a customer needs Sentry / Backtrace integration.
3. **Vendored deps refresh: triggered how?** A weekly bot PR (the model `cargo-vet` and Dependabot use)? A manual cadence? Per-CVE? Lean: per-CVE for the security-boundary set (a `rustls` advisory triggers a refresh); manual cadence otherwise.
4. **What about reproducibility of the npm pipeline?** `pnpm` with frozen-lockfile gets close, but the JS bundling step has its own non-determinism sources (timestamp comments in some bundlers, source-map-with-absolute-paths). `bun build` is deterministic in our experience but worth verifying. Lean: document the JS-pipeline reproducibility shape separately; v1 floor is "the Rust artifact is reproducible," v1.5 is "the JS bundle is reproducible too."
5. **How do plugin authors participate in reproducibility?** A plugin shipping its own debug-info to its own symbol server is non-trivial operational work. Lean: framework-published plugins follow the same discipline; third-party plugin authors are encouraged but not required. The `03-plugin-system/distribution-format.md` signed-tar bundle could optionally include debug-info; out-of-scope for v1.
