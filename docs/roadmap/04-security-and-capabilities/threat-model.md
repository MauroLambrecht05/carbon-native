# Threat model

This is the v1 threat model written down. Every other file in this epic — the codegen, the lockfile, the signing strategy, the network posture, the supply-chain checks, the secret discipline — only makes sense if there's a clear answer to "who is the attacker, what do they have, and what are we promising to protect against." This file is that answer. It is the document that ships as `SECURITY.md` at the repo root, with minor framing changes for the public audience (developers reading the docs site) versus the internal audience (us, deciding what to build).

The framing is deliberately narrower than the source material in `features/security/21-threat-models.md` proposes. That document enumerates eight attacker classes (malicious plugin author, malicious dependency, compromised update server, local secrets-extracting user, malicious app developer, stolen device, network-position attacker, compromised build machine) and offers full STRIDE-style mitigations for each. Most of those classes are real, and most of the mitigations are right in the long run. But the question this file answers is not "what could go wrong in principle, given infinite engineering budget"; it's "what are we protecting against in v1, given that we ship in months and not years, with a small team and a single-digit user count."

The v1 answer has to be smaller than the eight-class enumeration, because we cannot credibly claim defense against malicious plugins (we'd need microVM isolation, which is v2) or against nation-state attackers (which we never claim against). Being clear about what we're *not* claiming is as important as being clear about what we *are* claiming, because the alternative is a security story that promises everything and delivers nothing.

## The trust model

The v1 trust model is **trusted developer plus trusted plugins**. That sentence has two assumptions in it.

**The developer is trusted.** The person writing the carbon-native app is not the attacker. Their JS code is trusted to do whatever the capability surface lets it do; we are not trying to defend the user against a malicious app developer in v1. The reason: if a user has installed an app, they have made a trust decision about the developer. carbon-native cannot retroactively unmake that decision through runtime sandboxing, and pretending otherwise is the kind of theatre that produces "permission denied" prompts the user clicks through without reading. We follow the macOS/Windows/Linux desktop posture: the OS sandboxes the app; carbon-native makes the app's capability surface legible at install time and at update time. Beyond that, the developer is in charge of their app.

This puts us with classical desktop frameworks (Electron's main process is fully trusted; Tauri's Rust backend is fully trusted; Slint apps run with the user's full authority) and against the browser model (where every page is untrusted by default). Our threat model is the desktop one, not the browser one. The capability layer is a *clarity tool* for the developer and reviewer, not a *containment tool* for hostile JS.

**Plugins are trusted, and trusted means signed.** The plugins loaded at runtime — first-party plugins shipped with carbon-native, third-party plugins from a marketplace, user-installed plugins from a URL — are not arbitrary code. They have to be signed by an Ed25519 key whose public half is recorded in `carbon.toml` or `carbon-plugins.lock` before the runtime will load them. A plugin without a valid `.carbon_sig` section, or with a signature from an unknown publisher, fails to load with a clear error.

The signing chain is what makes "trusted plugin" a meaningful claim rather than a hope. We sign every first-party plugin with our team key; third-party plugins are signed by their authors with keys the user has decided to trust (recorded in their app's `carbon.toml`). If a plugin marketplace exists in v1.x, the marketplace operator countersigns; the user trusts the marketplace, the marketplace verifies the publisher, the publisher signed the plugin. There are layers, but at every layer the trust is anchored in a key the user has explicitly accepted, not in a TLS certificate or a download URL.

This is *not* a defense against a malicious plugin author. A signed plugin written by a malicious author can do whatever its capability declarations allow. The signing tells the user "this plugin is the one its author published"; the capability lockfile tells the user "this plugin can read these paths and call these origins"; the user's installation decision is the load-bearing trust step. Carbon-native's job is to not lie about either of those, not to substitute for the user's judgment.

## What v1 is in scope for

Given the trust model, the threats we are claiming defense against in v1 are:

**Tampering with installed binaries.** Once the user has installed a carbon-native app, a process running with user-level access (malware, an unrelated installer with bad hygiene, a misconfigured backup-restore) can in principle modify the app's binaries on disk. The defenses are platform code signing (Authenticode / codesign / GPG), the Carbon-internal `.carbon_sig` section (verified by the runtime before `dlopen`), and OS-level protections (Gatekeeper, SmartScreen, AppArmor profiles). Detailed in `code-signing-strategy.md`.

**Compromise of the update channel.** An attacker who controls the update server, a CDN edge node, or a network position between the user and the server can serve malicious bytes when the user's app polls for updates. The defenses are TLS 1.3 with cert pinning, the Ed25519-signed `latest.json` manifest, the platform code signature on the downloaded binary, and the anti-rollback counter that refuses to install a manifest with a lower version than the highest seen. These compose: an attacker who breaks any one of them still hits the next, and breaking all four simultaneously is a much higher bar than breaking any one. Detailed in `code-signing-strategy.md` and `network-security-stance.md`.

**A compromised dependency landing malicious code in our builds.** A maintainer of a Cargo or npm dep we depend on transitively gets compromised, or a typosquat lands in our dependency tree, or a build-script (`build.rs`, npm postinstall) executes attacker-controlled code at build time. The defenses are `cargo-deny` advisory checks, `cargo-vet` for the security-critical subset, npm `ignore-scripts=true`, network-restricted CI for build-script execution, and the SBOM published per release for downstream auditing. We are explicitly not aiming for SLSA L3 in v1; we are aiming for "the cheap high-leverage subset of the supply-chain checks." Detailed in `supply-chain-checks.md`.

**Network-position attackers (MITM on the wire).** TLS 1.3 minimum, cert pinning for the update server and other high-asset endpoints, vendored Mozilla CA bundle, no plaintext fallback, no telemetry. The carbon-native app's connection to its first-party endpoints is structurally hardened; the connection to user-supplied endpoints relies on standard TLS plus the `net.http` origin scope. Detailed in `network-security-stance.md`.

**Accidental disclosure of secrets through logs, panics, error wrappers, environment variables.** The `Secret<T>` type, `zeroize` on drop, OS keychain integration for long-lived secrets, the `--insecure-env` opt-in flag rejected in release builds. Structural rather than behavioural; the type system makes accidental disclosure require deliberate action. Detailed in `secret-handling.md`.

**Capability drift between code and manifest.** A developer adds a new `#[command(capability="net.http")]` annotation; the lockfile is regenerated; CI fails the PR until the lockfile is updated; the reviewer sees the diff and asks "why did this PR add a network capability?" This is what the capability codegen and the permission lockfile are for. The threat being addressed is the social one: "you didn't realise this PR widened the app's capability surface." Detailed in `capability-codegen.md` and `permission-lockfile.md`.

The five-bullet form of the v1 threat model: **tampering, update compromise, dependency compromise, MITM, accidental disclosure**, plus the meta-threat of **capability drift**. That's what we claim defense against. Each has an entry in this epic with its specific mitigations.

## What v1 is explicitly NOT in scope for

The honest list of things we are not claiming, deliberately, with reasoning for why we're not claiming them. This part of the document is the more important half. A security posture that overpromises is worse than one that underpromises, because it produces a culture of "well, we said we covered that, didn't we?" when the next CVE lands.

**Untrusted plugins.** A plugin written by a malicious author and signed by them can do whatever its declared capabilities allow. We do not run plugins in a process-level sandbox in v1. We do not run them in a microVM. We do not run them in a CHERI-style hardware-capability environment. They run in the same address space as the kernel, called via `dlopen`, with the host's authority modulated only by the capability check the runtime performs at the entry point. A plugin that has been granted `fs.read: paths=["./data/**"]` and `net.http: origins=["https://api.example.com/"]` and writes a backdoor that posts the contents of `./data/users/` to `https://api.example.com/exfil` is acting within its declared capabilities, which the user agreed to at install time. The capability lockfile makes that combination visible to a reviewer; the runtime cannot stop it.

This is the load-bearing scope choice. The source material (`features/security/02-sandbox-architecture.md`) proposes a four-tier model: in-process trusted, in-process hardened, subprocess, microVM. v1 ships only the first tier. The subprocess tier is plausible v1.x work and is evaluated in `03-plugin-system/sandboxing-tiers.md`; the microVM tier is killed for v1 and probably for the project's lifetime. The reasons are practical: subprocess plugins double the IPC envelope cost (per-call ~5–10 µs cross-process vs ~1 µs in-process) and quadruple the binary footprint (every plugin needs its own copy of the Rust runtime); microVM plugins are an order of magnitude worse on both axes. The performance differentiator vs Tauri/Electron — Bet 1 in `00-the-frame/the-five-load-bearing-bets.md` — would not survive that. We are choosing legibility over containment: the developer and reviewer can see what a plugin can do, but if they grant it broadly and the plugin abuses the grant, the runtime is not the line of defense.

**Untrusted JS app code.** The JS realm is trusted. There is no SES-style frozen-primordials hardening of the QuickJS host realm in v1. There is no compartment-per-plugin separation. There is no `eval` removal or function-constructor disabling. App code can construct closures, mutate prototypes, read every other module's global state, and inspect every plugin's exported surface. The reason is the same as for plugins: the user has installed an app written by the developer, and we are not pretending to defend the user against the developer's JS.

This means MetaMask Snaps' SES-isolation model is *not* what we're doing. SES is the right answer for "I'm executing untrusted JS in a host that needs to be protected from it" — which is MetaMask's situation, where a user installs a third-party Snap that runs inside the wallet. That's not our situation. Our situation is "I'm executing the developer's own JS, and the developer is who built this app." Frozen primordials and Compartments would be expensive (~10% startup overhead, ongoing compatibility friction with libraries that monkey-patch globals) and would buy us nothing against the threats we actually face. If carbon-native ever supports a Snap-like third-party-JS-extension model — which is a v2+ question — SES becomes interesting. v1 doesn't have one.

**MicroVM or process-isolation defenses against malicious plugins.** Per the above. The capability system is doing a different job: not containing a malicious plugin (which it cannot, in v1), but *making the plugin's capability surface legible to the user and reviewer* so that hostile capabilities don't slip in unnoticed. The capability system is primarily a clarity tool. It is also defense-in-depth against well-intentioned plugins that have a bug — a plugin that genuinely meant to read `./data/foo.json` but has a path-traversal bug and tries to read `/etc/shadow` will be denied because `./data/**` doesn't match. That's a real protection against a real class of bugs, and it's a reason the capability system has runtime teeth even in the trusted-plugin world. But it is not protection against an author who writes the plugin to abuse its grants on purpose.

**Side-channel attacks.** Spectre, Meltdown, Rowhammer, RAMBleed, GPU timing leaks, cache-timing extraction of crypto keys from speculative execution. The OS handles Spectre/Meltdown class through kernel-level mitigations. We don't have a GPU. The crypto we depend on (`aws-lc-rs` / `ring`) is constant-time at the primitive level. Beyond that, we are not running side-channel-resistant code in the JS realm; if an attacker has the ability to run arbitrary code on the user's machine to mount a side-channel attack against carbon-native, they have already won by simpler means.

**Anti-tamper, anti-debug, anti-VM, anti-cheat-style defenses.** These are theatre. The source material's `17-anti-tampering-attestation.md` agrees. A user with local access can attach a debugger, dump memory, hook our functions, and modify our binary. We do not waste cycles trying to prevent this. The mitigation for "secret extracted from binary" is "don't put secrets in binaries," which is the architectural answer. A user who bypasses paid features by patching the binary is outside our threat model; that's a business problem, not a security one.

**Hardware attestation (TPM PCR quotes, App Attest, DeviceCheck, Play Integrity).** Enterprise/DRM territory. No comparable framework ships these by default. carbon-native doesn't either, in v1. A specific enterprise customer could request it as a v1.x or v2 feature; absent that, it doesn't ship.

**Nation-state attackers with arbitrary zero-days.** Out of scope by definition. We design against current state-of-the-art mitigations; we do not promise to survive an unbounded budget. This is the same posture every other reasonable security document takes; we just write it down.

**Stolen-device defense.** If the user's device is stolen, the disk-encryption story belongs to the OS. We document that high-value secrets should be stored with `WhenUnlocked` accessibility (macOS Keychain) or equivalent. We don't ship a remote-wipe, anti-theft, or full-disk-encryption mechanism. Those are MDM and OS responsibilities.

**Coercion of the user (rubber-hose attacks).** Out of scope by definition.

**Insider threats at carbon-native (rogue maintainer with commit access).** Mitigated by code review, commit signing, branch protection, and the security-WG model in `supply-chain-checks.md`. Not mitigated by runtime defenses.

## The capability system, properly framed

Given the trust model, the capability system's role becomes clear: it is **primarily a clarity tool**, not a sandbox. It does several jobs:

It makes the app's capability surface visible to the developer at coding time. The annotation `#[command(capability="fs.read", scope=Paths(&["./data/**"]))]` is right there in the code; a developer cannot accidentally widen it without editing it.

It makes the app's capability surface visible to the reviewer at PR time. The lockfile diff shows the delta. A reviewer reading a PR that says "fix typo in error message" and seeing `+ shell.spawn` in the lockfile asks the right question; without the lockfile, they would never know.

It makes the app's capability surface visible to the user at install time. The signed installer bundles the lockfile; the install UX can show "this app requests these capabilities" not as a click-through prompt (we are not Android) but as transparency. The user's installation decision is informed.

It is defense-in-depth against well-intentioned bugs. A path-traversal bug in a trusted plugin is caught by the runtime check, not because the plugin is malicious, but because the bug produces a path outside the granted scope. The TOCTOU-resistant canonicalisation in `capability-codegen.md` is doing real work against real classes of bugs.

It is *not* a malicious-plugin sandbox. A plugin that genuinely wants to abuse its grants will succeed at abusing them within their scope. The capability system narrows the scope; it does not narrow the intent. We are clear-eyed about this.

The phrasing the marketing and the docs should use, drawn from this framing: "carbon-native makes your app's capability surface legible — to you, to your reviewers, to your users — and enforces it at runtime as defense-in-depth. It is not a sandbox against malicious plugins; we trust the plugins you install, and we make it easy for you to see what they can do."

That phrasing is honest. It is also, against Tauri and Electron, a meaningfully better story, because Tauri's capability files are hand-written (drift) and Electron's IPC bridge is by-convention (no enforcement). Legibility plus runtime enforcement plus reasonable defaults is genuinely better than what those frameworks offer. We don't need to claim sandbox-against-malice to claim that.

## Operational discipline

A few practices around the threat model that don't fit cleanly into any feature brief.

**SECURITY.md committed to the repo.** A condensed version of this document lives at the repo root, following the GitHub convention. It documents how to report vulnerabilities (the security WG email, optionally a PGP key for sensitive reports), the disclosure timeline, the supported versions, and a high-level summary of the threat model. The full version (this file) lives in the roadmap; the SECURITY.md cross-links here.

**Quarterly ambient-authority review.** Every quarter, the security WG reads through the kernel's external surface — every plugin command, every host API exposed to JS, every place the kernel reads a file or opens a socket — and asks "is this surface guarded by a capability?" Things that aren't get either capability-gated or documented as deliberately unguarded with reasoning. This is the prophylactic against ambient authority creeping back in. The review is documented; gaps are tracked as issues.

**Threat-model updates with each minor release.** When a new feature ships that changes the trust model — a subprocess-plugin tier landing in v1.x, a new high-asset endpoint added to the network plugin, a third-party-JS-extension model introduced in v2 — this document is updated to reflect the change. Each update is part of the release notes for that minor. The trust model is not allowed to drift quietly.

**Security-WG signoff on capability widening.** Adding a new capability to the curated `carbon-capabilities` set requires explicit security-WG review. Not because cap-id allocation is precious (it isn't; the cap-id space is large), but because each new capability is an expansion of the trust surface. The review asks: what does this capability authorize, what's its threat class, what scope shapes does it support, what's the migration path for existing plugins. Routine; documented.

## Detection and incident response

When something does go wrong — an advisory lands against a dep we ship, a user reports a tampered binary, a researcher discloses a vulnerability — the response process is documented in SECURITY.md. The shape:

A reporter contacts the security WG. The WG triages within 72 hours: severity (critical / high / medium / low), affected versions, whether a workaround exists. Critical issues get same-day response — pulled from the registry, advisory published, fix shipped within a week. High-severity within two weeks. Medium and low through the normal release cycle.

The process publishes a CVE through the GitHub Security Advisory mechanism, which routes to the National Vulnerability Database. The advisory describes the issue, the affected versions, the fix, and credits the reporter. Embargo periods are respected (typically 90 days for high-severity, shorter for actively-exploited).

The detection signals — `cargo-audit` daily runs, the SBOM cross-referenced against OSV, user reports through GitHub Issues with a `security` tag, monitoring of the Rekor transparency log if/when we adopt Sigstore — are wired into the security WG's intake. Most issues will come from the daily `cargo-audit` job; that's the high-volume, low-severity input. Researcher reports are the low-volume, high-severity input.

## Open sub-questions

1. **What's the exact disclosure-timeline policy?** 90 days from report to public disclosure is the Project Zero default; 14 days is the OpenSSF "actively exploited" path. Probably 90 days for the standard case, with a fast-track for actively-exploited issues. The policy goes in SECURITY.md verbatim.

2. **Do we maintain a public list of supported versions?** Probably yes, with a documented EOL policy: each minor is supported for 6 months after the next minor ships, security fixes are backported during that window, and out-of-window versions get advisory-only treatment ("upgrade to fix"). Documented in SECURITY.md.

3. **What's the relationship between the threat model and the "carbon perms audit" CLI?** The CLI dumps the running app's effective capability set; it could also cross-reference against the threat-class table from this document, surfacing "this app holds 3 `arbitrary_code_execution`-class capabilities, here's what they are." Probably v1.x; the primitives are in v1.

4. **Should the threat model document version itself separately from the framework?** A v1.0 threat model for carbon-native v1.0 ships in a v1.0 SECURITY.md; an extended v1.5 threat model with the subprocess plugin tier ships in v1.5's SECURITY.md. Probably yes — the threat model evolves with the framework, and treating it as a living document with explicit version stamps is part of the discipline.

5. **What's the policy for security-research engagement?** A formal bug-bounty program is premature for v1 (we don't have the volume to justify the operational overhead), but a documented "responsible disclosure thanked in release notes" stance is cheap. Probably v1 ships the gratitude policy; v1.x considers a paid bounty if user volume justifies it.
