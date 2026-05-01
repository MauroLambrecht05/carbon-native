# Security & Sandboxing

## Why this is Tier 0

The DSL's `@needs` is currently a *manifest* mechanism — it collects permissions at build time. That's necessary but not sufficient. A malicious plugin can lie in its `plugin.toml`, a tampered binary can claim capabilities it shouldn't have, and a transitive plugin dep can pull in code no one reviewed. **`@needs` without runtime enforcement, plugin signing, and a lockfile is theatre.**

Tauri got this right after a few painful versions: capability tokens, signed updates, allowlisted commands per window. Electron got it wrong for years and is still paying. Flutter mostly punts (mobile OSes do the sandboxing). Carbon is desktop-first with native plugins, so the sandbox is *Carbon's job*.

## Pillar location

```
security/
├─ capabilities/    # token system, runtime checker
├─ sandbox/         # OS-level isolation per plugin (where supported)
├─ signing/         # plugin signing, verification, key management
├─ supply-chain/    # lockfile, registry, audit
└─ updater/         # signed app + plugin updates
```

## Capability tokens at runtime, not just at build

Every `native fn` call carries a static permission token (collected by the Babel pass from `@needs`). The runtime maintains the *granted* set per app and per plugin. On invoke:

1. Static token attached to call site (build-time, can't be forged at runtime).
2. Runtime checks: is this token in the granted set for this plugin?
3. If not, throw — loud, traceable, logged via observability.

Tokens are **structured, not stringly compared**: `Cap("fs", "read", "assets/")` not `"fs:read:assets/"`. The structure lets the matcher do path containment, host wildcarding, etc. without parsing strings every call.

## Plugin sandboxing

Honesty first: full sandboxing of native code is hard. The realistic levels:

1. **Process isolation per plugin (default).** Each plugin runs in a child process; IPC over pipe; the engine never loads untrusted code in-process. Costs per-call latency, gains crash isolation and easier OS-level sandboxing.
2. **OS sandbox where available.** macOS sandbox-exec / Windows AppContainer / Linux seccomp+landlock. Per-plugin sandbox profiles derived from declared capabilities.
3. **WASM plugin tier.** A second plugin model alongside Rust/Zig: WASM plugins (via Wasmtime) for fully sandboxed extensions. Lower performance ceiling but zero-trust possible. Make this an explicit *third* SDK target.

Don't pretend Rust plugins are sandboxed by being Rust — they aren't. Be explicit about the trust model in the docs: "native plugins are *contained* (process isolated) but not *untrusted* (they have arbitrary syscall access if the OS sandbox doesn't intercept)."

## Plugin signing

Mandatory in production builds, optional in dev. Workflow:

1. Plugin author generates an Ed25519 keypair; publishes the public key on a verified channel (DNS, well-known URL, code repo with provenance).
2. Plugin builds are signed with the private key; signatures embedded in the plugin bundle.
3. Carbon CLI verifies signatures on install and on each load.
4. App-level policy in `carbon.config.ts` declares trusted publishers.

Sigstore (cosign + Rekor) is the right backbone — keyless signing, transparency log, growing ecosystem. Use it; don't roll your own PKI.

## Supply chain: lockfile + registry

`carbon.lock` pins every plugin to a content hash. Resolves reproducibly. Refuses to load plugins not in the lockfile. This is npm/pnpm/cargo standard; the surprise would be *not* having it.

A first-party registry isn't strictly required — plugins can resolve from git URLs, file paths, OCI registries — but a default index (`registry.carbon.dev`) lowers friction and gives a place to host audit metadata. Don't gate on running the registry; allow any OCI-compliant registry from day one (Docker Hub, GHCR, self-hosted).

`carbon audit` cross-references the lockfile against a vulnerability feed (OSV) and Sigstore transparency log.

## App auto-updates

Sparkle-style: signed delta updates over HTTPS, public-key pinned, rollback on integrity failure. Tauri's updater is a reasonable reference. Same Ed25519 key infrastructure as plugin signing — one PKI, two consumers.

## v1 vs later

**v1:** capability tokens enforced at runtime, process-isolated plugins, Ed25519 signing of plugin bundles, lockfile, basic `carbon audit`, signed app updates.
**Later:** OS sandbox profiles, WASM plugin tier, Sigstore keyless signing, transparency log integration, registry, plugin sandbox observability in devtools.

## Risks & dependencies

- Process-per-plugin latency. Mitigate with batched IPC (the DSL already plans coalescing).
- WASM plugin tier doubles the SDK surface. Worth it but expensive — defer to v2.
- Signing key management is where most projects fail. Document key rotation explicitly; use Sigstore to avoid long-lived secrets where possible.
- Depends on: SDK (manifest schema), DSL (token emission), language tooling (lockfile diagnostics), updater integration with build pipeline (09).
