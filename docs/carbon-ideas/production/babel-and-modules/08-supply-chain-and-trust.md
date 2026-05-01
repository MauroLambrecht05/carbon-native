# 08 — Supply Chain and Trust

## Problem

The moment Carbon admits Node packages as plugins, it inherits npm's supply-chain risk. `event-stream`, `colors.js`, `node-ipc`, `ua-parser-js`, `coa`, `rc` — the historical record is unkind. Carbon's native plugin tier already had a trust model (Rust + Zig, signed by author, vetted by registry). The Node tier needs equivalent guarantees, and ideally a unified one.

## Threat model

A malicious or compromised plugin can attempt to:

1. **Exfiltrate source code or credentials** (read `~/.aws/credentials`, env vars, project files).
2. **Tamper with build output** (inject backdoors into shipped JS/WASM).
3. **Run arbitrary code at install time** (npm's `postinstall` is the canonical attack surface).
4. **Pivot to host network** (call out to attacker-controlled servers).
5. **Persist** (write to crontab, login items, shell rc files).

The plugin runtime determines which of these are inherently possible.

## Tier-by-tier defense

### Native (`runtime: "native"`, `.node` via napi-rs)

- **Capabilities enforceable:** none at the OS level. Once `dlopen`'d, the plugin has the host's full process privileges.
- **Mitigations:**
  - Strong vendor trust: prebuild verification (artifact hash in `carbon-plugins.lock`), npm provenance attestation required, Sigstore signature on the prebuild release.
  - User explicit approval: `carbon plugin add @scope/foo` for a `runtime: native` plugin prompts with capability summary; CI mode requires `--accept-native` flag.
  - Carbon-registry curation: only registry-blessed publishers can mark a plugin `tier: trusted`; everything else is `tier: third-party` and prompts harder.
- **Reality:** native plugins are the equivalent of `cargo install` — the user has decided to trust this code with full host access. Document this clearly.

### WASM (`runtime: "wasm"`, Wasmtime)

- **Capabilities enforceable:** everything. WASI preview1/2 has no syscalls except those the host wires in.
- **Default deny.** A fresh Wasmtime store has no `fs`, no `net`, no `clock` beyond `monotonic_now`, no `random`.
- **Capability vocabulary** (proposed):

  ```
  fs.read:<glob>           # read files matching glob
  fs.write:<glob>          # write files matching glob
  net.connect:<host:port>  # outbound TCP/UDP to host (with wildcards)
  net.listen:<port>        # bind to port
  proc.spawn               # run subprocesses (rarely granted)
  env.read:<var>           # read environment variable
  clock.realtime           # access wall clock (timing attacks)
  random.secure            # CSPRNG (almost always granted)
  ```

  Globs scoped to project root by default (`fs.read:**/*.tsx` means under the project, not the filesystem).
- **Manifest declaration is contract.** A plugin requesting `net.connect:*` is saying so out loud in `package.json`. Code review and `carbon plugin add` UX surface this.
- **Verification chain:** `package.json` capabilities → `carbon-plugins.lock` capabilities (must match) → Wasmtime store wiring (only declared capabilities are linked).

### JS (`runtime: "js"`, worker / isolate)

- **Worker pool venue:** sandboxing is best-effort. Capabilities are enforced by Carbon wrapping `fs`/`net`/etc. before the plugin loads, but a determined plugin can break out (Node's vm module is not a security boundary).
- **Isolate venue (`deno_core`):** real sandboxing. Default-deny ops; only declared capabilities get registered.
- **Recommendation:** the worker venue is for *trusted* JS plugins (the Carbon-team-published utilities); the isolate venue is for *third-party* JS plugins. The plugin manifest selects.

## Install-time hardening

`postinstall` scripts are the dominant npm attack vector. Carbon's installer (`carbon plugin add`) does **not** invoke `npm install` directly with default settings. Instead:

- Use `pnpm install --ignore-scripts` (or equivalent npm/yarn flags). All `postinstall` scripts disabled by default.
- For plugins that legitimately need `postinstall` (typically to download a prebuilt binary — exactly what we want to scrutinize), the plugin manifest declares `carbon.installScripts: ["fetch-prebuild"]`. The installer prompts for explicit allow.
- napi-rs prebuilds work via `optionalDependencies`, not scripts. They install without needing this exemption.

## Provenance and signing

### npm provenance attestations

GitHub-published npm packages can ship with [npm provenance](https://docs.npmjs.com/generating-provenance-statements) — a Sigstore-backed attestation linking a published tarball to the GitHub Actions run that produced it. The attestation is verifiable without a private key.

- **Carbon enforcement:** `carbon plugin add` checks for provenance; absence is a yellow warning, presence is a green checkmark. Strict mode (CI, security-conscious projects) refuses non-attested.
- **Lockfile field:** `provenance = "sigstore:..."` recorded for reproducibility.

### Sigstore for arbitrary plugins

Plugins from non-npm sources (carbon-registry, git URLs) can sign artifacts with `cosign`. Carbon's loader verifies the signature against the publisher's identity (an OIDC subject like a GitHub username, an email, or a Carbon-registry-issued identity).

### What we already have for native plugins

Carbon's existing native plugin trust model (Rust + Zig, presumably with author signing and registry attestation) extends naturally:
- Same Sigstore-based identity for npm-published Carbon plugins.
- Same revocation list (`carbon-revocations.json` fetched periodically; refuses to load any plugin whose signing identity is on the list).
- Same `tier: trusted | third-party | local` classification.

## Lockfile integrity

`carbon-plugins.lock` records:

- Tarball SHA-512 (npm-compatible `integrity` field).
- Loaded artifact blake3 hash (`.wasm` / `.node` / bundled JS), independent of tarball — catches tarball-internal tampering and locks the *exact bytes Carbon will execute*.
- Provenance attestation pointer.
- Capability set (committed to source; CR-visible).

Any drift between manifest and lockfile aborts the build with a clear diff.

## Runtime auditing

A `--audit` mode for `carbon dev` and `carbon build`:
- Logs every capability use (`fs.read /home/me/project/src/foo.tsx`, `net.connect example.com:443`).
- Aggregates to a report at the end of the run.
- Diffs against declared capabilities — a plugin that *declared* `fs.read:**/*.tsx` but only ever read `*.tsx` files passes; a plugin that declared `net.connect:*` but used it gets flagged in the report for downscoping.
- Optional: continuous mode that *enforces* observed capabilities on subsequent runs.

This is the same pattern as Linux's `seccomp` learning mode, or Capslock for Go.

## Recommended direction

- **v1.2:** ship capability declarations in the manifest, enforce them via Wasmtime wiring (WASM tier) and `deno_core` op registration (isolate tier). Worker tier is enforce-best-effort.
- **v1.2:** require npm provenance for `tier: trusted`; warn on absence elsewhere.
- **v1.3:** ship `--audit` mode.
- **Always:** native plugins are an explicit user-trust decision; document and prompt.

## Open questions

- Does Carbon ship its own revocation list, or does it federate to npm/Sigstore? Probably both — npm advisories for npm-source plugins; Carbon-specific for registry-hosted.
- How fine-grained should `fs.write` globs go? `**/*.tsx` is too coarse if a plugin only needs to write `.carbon/cache/`. Aim for one capability per intent.
- Capability composition across plugin chains: if plugin A grants plugin B's host access, what's recorded? The chain is flat from the host's view; record the originating plugin in the audit log.

## Effort sizing

Capability vocabulary + Wasmtime wiring: 2 dev-weeks. `deno_core` op gating: 1 dev-week. npm provenance verification: 3 dev-days. Lockfile integrity diffing: 3 dev-days. `--audit` mode: 1 dev-week. Total: ~5 dev-weeks for the full trust layer, ideally landed alongside the WASM/isolate runtimes (`05`/`07`).
