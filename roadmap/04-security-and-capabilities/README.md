# 04 — Security and capabilities

This is the epic where carbon-native's security story becomes a load-bearing feature instead of a checklist. The bet is in `00-the-frame/the-five-load-bearing-bets.md` (Bet 4): making capability declarations a *derived* artifact — collected from `#[command(capability="...", scope=...)]` annotations in the source, written into a lockfile that lives in version control, surfaced as a diff in PR review, and enforced at runtime by an integer-indexed handle table — is what makes carbon-native genuinely better than Tauri at security ergonomics, without giving up the perf differentiator.

That sentence has a lot in it. The rest of this epic unpacks each piece, and lays out the supporting work that has to happen alongside the codegen for the security story to hang together: signing, secret handling, network posture, supply-chain checks, the threat model document. Most of these are smaller features that wrap around the central capability work; one (the codegen itself) is a multi-month build.

## Why this is its own epic

Two reasons. First, capability codegen is the only feature on the v1 roadmap that materially differentiates carbon-native from Tauri at the developer-experience level. Tauri 2 makes you hand-write `capabilities/*.json` files that reference command identifiers; the build validates that every invocation has a matching capability, but you still write the capability file and the code separately and the two drift. Deno's runtime flags (`--allow-read=path`) prompt at the first violation. Android's manifest permissions are hand-written and famously drift from the code that uses them. None of these projects has solved the drift problem because they treat the manifest as the source of truth and the code as the consumer. We treat the code as the source of truth and the manifest as the derivation. Done well, this means a reviewer reading a PR sees `+ fs.write: scope=["./logs/**"]` in `carbon.permissions.lock` the same way they see `+ tokio = "1.42"` in `Cargo.lock`, and they can decide whether the change is what they meant. Done badly, this is just bureaucracy with extra ceremony.

Second, the capability work is the wedge that pulls a half-dozen other security workstreams along with it. The signing scheme has to verify that the loaded plugin's capability claims match the lockfile's grants. The threat-model document has to describe what the capability system protects against (and what it doesn't). The supply-chain checks have to keep a malicious dependency from sneaking unsigned `unsafe` code past the cap layer. The secret-handling discipline (`secrecy::Secret<T>`, OS keychain) has to work alongside capabilities, not orthogonally to them. Without the central capability work, each of those is a free-floating concern; with it, they form a coherent posture.

## Today's state

Mostly skeletal, deliberately so. The kernel currently parses `plugin.toml` capability declarations as strings, validates them against the app's `carbon.toml [plugins.<name>] capabilities = [...]` grants at plugin-load time, and that's it. The granularity is coarse: you grant `clipboard`, not `clipboard.read: types=["text/plain"]`. There's no codegen. There's no lockfile. There's no `@needs` collector wired into the build pipeline. The host has no per-realm capability table; capabilities are global to the loaded plugin set. There's no signing of plugins; we load `.dll`/`.so`/`.dylib` files from absolute paths with zero integrity check beyond what the OS does. There's no threat model document committed to the repo. There's no `Secret<T>` discipline; secrets live as raw `String` in plugin code, which means they leak into log lines, panic messages, and `Debug` printouts without anyone noticing until production.

We are also one accidental string-concatenation away from being unable to claim a security story at all. Every "the capability system is the differentiator" claim in the marketing is a claim we currently cannot back up with code. Closing that gap is what this epic is about.

## What this epic covers

Everything that affects either the capability surface that JS app code and plugins see, the trust boundary between the kernel and a loaded plugin, the trust boundary between the developer's machine and the build artifact, or the trust boundary between the build artifact and the user's running app. That is a wide span. The epic is held together by the principle that **capabilities are the ground truth**: every interesting question about whether a particular call is allowed reduces to "does this realm hold the capability that authorises this operation, and is the operation within the scope of the capability?"

Specific deliverables:

- **Capability codegen.** The flagship feature. `#[command(capability="fs.read", scope=Paths(["./data/**"]))]` is the surface; the macro generates the manifest entry, the TS client binding, the runtime check, the threat-class annotation, and the lockfile contribution. This is `capability-codegen.md`, the longest file in the epic.
- **Handle-vs-string dispatch decision.** Per-call capability check has to be integer-indexed (~1 ns) for the perf story to hold. String-keyed dispatch (~30–60 ns) is what every other framework does and is what we have to consciously reject. Per-call HMAC (which the source material in `features/security/06-ipc-protocol-security.md` proposes) is even worse and must be rejected for in-process IPC. This is a CHOICE file (`handle-vs-string-dispatch.md`) because the trade-off is real and the decision shapes the whole runtime.
- **Permission lockfile.** `carbon.permissions.lock` derived from the codegen, checked into VCS, gated by CI. The mechanical detail of how it's generated, when CI fails, and what a reviewer sees in the PR diff.
- **Secret handling.** `secrecy::Secret<T>` everywhere, `zeroize` on drop, clippy ban on `Debug` for secret types, OS keychain integration via `keyring-rs`. The discipline that makes "we don't leak tokens into logs" a structural property rather than a hope.
- **Network security stance.** rustls + Mozilla CA bundle + TLS 1.3 mandatory + cert pinning for the update server, all of which lives in the `carbon-net` plugin (which is where networking lives in carbon-native, per `02-binary-size-and-cold-start/`), not in the kernel. What we're explicitly *not* doing in v1: DoH, mTLS for arbitrary endpoints, ECH.
- **Supply-chain checks.** `cargo-deny`, `cargo-audit`, `cargo-vet` for sensitive crates, npm `ignore-scripts=true`, network-restricted CI for `build.rs` execution. SLSA L3 attestation and Sigstore Rekor publication land in v1.x, not v1.0 — they're operational discipline that's expensive to set up wrong.
- **Threat model.** The actual v1 threat model, written down. The trusted-developer + trusted-plugins assumption, what is and isn't protected, what becomes scope only when we have a paying enterprise customer asking for it. Committed as `SECURITY.md` at the repo root.
- **Code signing strategy.** Three layers: platform-native (Authenticode on Windows, codesign+notarytool on macOS, GPG on Linux), Carbon-internal (`.carbon_sig` section per binary), and update-manifest signing (Ed25519 over `latest.json`). Cloud HSM integration via `signCommand` so we don't have a single-laptop-cert SPOF.
- **Formal verification question.** The source material is enthusiastic about Verus, Kani, EverParse, HACL\*, TLA+. Most of those are wrong for v1; one (TLA+ spec of the capability state machine) is plausibly worth two weeks of a senior engineer's time. This is a CHOICE file (`how-much-formal-verification.md`) because the temptation to over-invest is real and we should make the decision deliberately.

## What this epic does NOT cover

A lot of things, deliberately:

- **Sandbox tiers (subprocess, WASM, microVM).** Per the v1 trust model — trusted developer, signed plugins from the developer or vetted third parties — out-of-process plugin isolation is a v2 problem. The source material in `features/security/02-sandbox-architecture.md` proposes a four-tier model (in-process, in-process hardened, subprocess, microVM); only the first two are v1 work, and both layer on top of the capability system rather than replacing it. The subprocess tier and the WASM tier are evaluated in `03-plugin-system/sandboxing-tiers.md`, not here. The microVM tier and CHERI hardware-capability hardware are killed for v1 and probably forever.
- **JS engine hardening (frozen primordials, SES-style lockdown, removing `eval` from app realms).** That's `03-plugin-system/` and `05-build-pipeline/` territory. The capability layer doesn't care whether the calling code is in QuickJS, in a plugin, or in the kernel itself; it checks the realm's capability table and decides. Hardening QuickJS is its own concern and lives where it primarily belongs.
- **IPC parser security (canonical MessagePack decoder, fuzzing the wire format).** That's `03-plugin-system/ipc-design.md` and `05-build-pipeline/`. The capability layer assumes the wire is sound; the wire's soundness is its own engineering problem.
- **Renderer security (image decoder isolation, font parser hardening, GPU process boundary).** Most of `features/security/13-renderer-security.md` doesn't apply to us at all: we use `tiny-skia` (memory-safe Rust port of Skia's CPU paths) and `fontdue` (memory-safe Rust font rasterizer). There's no Skia C++ codepath to sandbox, no FreeType to protect against malformed font files, no GPU process boundary to engineer. The handful of items that *do* apply (bound image dimensions, strip EXIF, single bundled font, refuse unused codec types) live in `07-renderer/` where they belong; they are not security-epic concerns. This is a place where being a smaller framework genuinely simplifies the security story.
- **Per-frame paint-time security (timing attacks, side channels through repaint timing).** The source material's `15-side-channels.md` worries about Spectre/Meltdown family attacks, Rowhammer, RAMBleed, GPU timing leaks. None of those are in the v1 threat model. The OS handles Spectre. We don't have a GPU. The doc itself agrees that user-mode mitigations for Rowhammer are "do not over-rotate." Out of scope.
- **Anti-tamper, anti-debug, anti-VM, code obfuscation.** All theatre. The source material in `features/security/17-anti-tampering-attestation.md` agrees. We never ship them.
- **Hardware attestation (TPM PCR quotes, App Attest, DeviceCheck, Play Integrity).** Enterprise/DRM territory. No Tauri/Electron alternative ships this and we won't either, until and unless an enterprise customer pays for it.

## Files in this epic

- **`README.md`** — this file. Epic overview.
- **`capability-codegen.md`** — the flagship feature brief. The macro, what it generates, how it integrates with the build pipeline, what the JS surface looks like, what the lockfile entry looks like, how runtime enforcement works.
- **`handle-vs-string-dispatch.md`** — **CHOICE.** Integer-indexed handle table vs string-keyed hashmap vs hybrid. Per-call HMAC explicitly rejected for in-process IPC.
- **`permission-lockfile.md`** — feature brief. `carbon.permissions.lock`, derivation rules, CI gate, PR-diff visibility. Modeled on `Cargo.lock` and `pnpm-lock.yaml`.
- **`secret-handling.md`** — feature brief. `secrecy::Secret<T>`, `zeroize`, clippy lint banning `Debug` derives on secret-bearing structs, `keyring-rs` for OS-native storage.
- **`network-security-stance.md`** — feature brief. rustls, Mozilla CA bundle, TLS 1.3 minimum, cert pinning for update server, all in the `carbon-net` plugin. What's deferred: DoH, mTLS for app endpoints, ECH.
- **`supply-chain-checks.md`** — feature brief. cargo-deny, cargo-audit, cargo-vet for the high-risk subset, npm `ignore-scripts=true`, network-restricted CI build.rs. SLSA L3 + Sigstore Rekor as v1.x.
- **`threat-model.md`** — feature brief. The actual v1 threat model. Trusted developer + trusted plugins. What's not in scope (untrusted plugins, untrusted JS, network attacker on the IPC channel). Goes into `SECURITY.md` at the repo root.
- **`code-signing-strategy.md`** — feature brief. Per-OS signing, internal `.carbon_sig`, updater manifest signing — three distinct layers. Cloud HSM via `signCommand`.
- **`how-much-formal-verification.md`** — **CHOICE.** TLA+ spec of capability state machine vs Verus/Kani/EverParse vs nothing. The temptation is real; the call is yours.

## Reading order

If you're starting fresh: read `threat-model.md` first, because every other file makes sense only against the threat model. Then `capability-codegen.md` because that's the load-bearing feature. Then `handle-vs-string-dispatch.md` because that's the call that has to be made before the codegen specs the runtime check.

If you're focused on getting v1 shippable: `code-signing-strategy.md` plus `permission-lockfile.md` plus `supply-chain-checks.md`. Without those three, we cannot in good conscience let users install carbon-native apps from the internet.

If you're worried we're under-investing in security: read `how-much-formal-verification.md`. The honest answer is "we're under-investing only if you measure us against seL4, which we're not." Against Tauri and Electron we are over-investing — capability codegen alone is more rigour than either ships.

## Status snapshot

Working today: skeletal capability validation at plugin load (string-based, coarse-grained, no scope). Plugin manifest schema exists in basic form in `plugin.toml`. App-level capability grants in `carbon.toml`. Nothing else.

Missing today: codegen (the whole thing), handle-id dispatch, per-realm tables, scope canonicalisation, the lockfile, signing of any kind, the threat-model document, secret-handling discipline, all the supply-chain check infrastructure, network security posture (we don't ship a network plugin yet so this is moot but it's about to become un-moot when `carbon-net` lands).

The biggest open decision is `handle-vs-string-dispatch.md`. The biggest pile of missing work is the capability codegen itself. The biggest opportunity for marketing impact is the lockfile diff — "see your app's capability surface change in your PR" is a sentence Tauri can't say and Electron isn't in the same conversation about.

## What v1.0 success looks like

A new `#[command(capability="fs.write", scope=Paths(["./data/**"]))]` annotation, somewhere in plugin code, becomes a manifest entry, a TS client binding, a runtime cap check, a threat-class annotation, and a `carbon.permissions.lock` line — all from one source of truth, with CI failing if any of those drift. A reviewer sees the lockfile diff and asks the right question. A signed plugin loads, an unsigned plugin doesn't, and a tampered plugin doesn't load with a clear diagnostic. `Secret<T>` types are used for tokens throughout the codebase and clippy fails the build if anyone derives `Debug` on a struct containing one. `cargo-deny` and `cargo-audit` are wired into CI and fail PRs that introduce yanked crates or RustSec-flagged advisories. `SECURITY.md` exists at the repo root and is up to date. The update channel is signed with Ed25519 and the public key is pinned in the binary. `carbon-net` ships with rustls + Mozilla CA bundle + TLS 1.3 minimum and pins the update-server cert.

That's not a small list; it's a substantial epic. But each piece is well-scoped and most have clear prior art. The risk isn't whether we can build any individual piece — it's whether we keep the perf differentiator while doing so. That's why `handle-vs-string-dispatch.md` exists.

## Open sub-questions for the epic as a whole

These are questions that span multiple files in the epic, and that you should hold in mind as you read the individual feature briefs:

1. **Is per-window capability scoping a v1 deliverable, or v2?** The source material in `production/v2/04-sandbox-and-security.md` describes per-window scoping as v2 work. Tauri 2 ships it as a v1 feature. We could ship it as v1 if the codegen is shaped right; we could also defer until per-window UX is understood. The CHOICE file `handle-vs-string-dispatch.md` touches this, because per-window means per-realm cap tables.
2. **Do we ship Sigstore-keyless signing in v1, or stay with Ed25519 + a public key in `carbon.toml`?** Sigstore is the v2 path per the triage; v1 wants the simpler thing. But v1 with a single Ed25519 root key is a 2014-grade story; v1 with `keyring` field for rotation is reasonable. Decided in `code-signing-strategy.md`.
3. **What's the granularity floor below which capabilities become noise?** `fs.read` with no scope is too broad; `fs.read: paths=["./data/users/by_id/<id>.json"]` per-id is absurd. The source material wants per-record granularity in places; we should reject anything finer than "globbed directory subtree" for v1. This is implicit in `capability-codegen.md` but worth explicit decision.
4. **How do plugins delegate capabilities to each other?** Plugin A calls plugin B; B needs `fs.read`. Whose cap set governs — A's, B's, intersection, union? The triage agrees with Tauri 2 (callee declares its own needs). This is in `capability-codegen.md`'s "delegation" section but the decision is open.
5. **What does revocation look like?** A user grants a plugin `net.http`, later changes their mind. Today there's no UI to revoke. v1 ships "edit `carbon.toml`, restart"; v1.x might ship per-plugin runtime revocation; v2 might ship OS-level integration (macOS TCC). The threat-model file lists this as residual risk.
