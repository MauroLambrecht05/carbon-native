# Sandbox v2 and Security

v1 ships process-isolated plugins with documented "contained but not untrusted." v2 makes the sandbox real, scopes capabilities per-window, and attests the running plugin set.

## 4.1 OS sandbox profiles derived from declared capabilities

**Goal.** An app's `carbon.permissions.lock` becomes the OS sandbox profile — no hand-written profile per platform.

**What ships.**

A capability-to-profile compiler that emits, per target:

- **macOS:** `sandbox-exec` profile (Scheme s-exp). The engine `posix_spawn`s the renderer/plugin process with the profile applied. Capabilities map to `(allow file-read* (subpath ...))` etc.
- **Windows:** AppContainer SID, fired via `CreateProcessAsUser` with a token built from declared device/file capabilities. Brokered file open via the engine for paths outside the container.
- **Linux:** `seccomp-bpf` filter (allowlist of syscalls) plus `landlock` ruleset (filesystem) plus `setresuid` to a per-app uid range when running as root-installed.

The compiler lives in `carbon-bundler` (v1 crate) and emits the profile alongside the installer. At runtime, the engine refuses to spawn a child that disagrees with the lockfile.

**Why now.** v1 polish checklist explicitly defers these. v2 has the lockfile + capability set stable enough to compile from.

**Risks.** Profiles too tight break legitimate plugin behaviour. Mitigation: dev mode runs with profile in *complain* (audit) mode; CI runs with *enforce*. Mismatched audit hits surface as actionable diagnostics in `carbon doctor`.

**Effort.** L per platform; multi-quarter aggregate. Linux first (seccomp+landlock are best-documented), macOS second, Windows third.

## 4.2 Per-window capability scoping

**Goal.** A "settings" window cannot call `fs.write` even if the main window can.

**What ships.**
- `carbon.config.ts` gains `windows.<id>.capabilities = [...]`. Window identity is part of every IPC envelope (already wire-format-supported in v1's IPC schema).
- The engine maintains a per-window capability set; commands check the calling window's set, not the global app's.
- Tauri v2's capability/window mapping is the model; Carbon adopts the same mental model and JSON shape so docs translate.
- DSL: `@needs("fs:read")` inside a component bound to a window namespace contributes only to that window's capability set.

**Why now.** v1 ships "app-wide capabilities." Windows are first-class in v2 (item 5); per-window scoping is the security half of that.

**Risks.** Windows opened by user actions vs configured windows have different capability provenance. Mitigation: dynamic windows inherit the spawning window's capabilities by default; widening requires an explicit grant API the user UI consents to.

**Effort.** M.

## 4.3 Cryptographic attestation of running plugin set

**Goal.** A user (or their MDM, or their auditor) can ask the running engine: "what plugins are loaded, are they the lockfile-approved ones, signed by whom?" and get a verifiable answer.

**What ships.**
- On boot, the engine computes a Merkle root over `(plugin_id, version, sha256, signature)` for every loaded plugin.
- The root, plus a nonce and timestamp, is signed by an engine-resident ed25519 key bound to the user account at install (key in OS keyring).
- A `carbon attest` CLI command and an in-process API expose the attestation blob.
- `carbon attest verify` against a published policy file (signed by the org) checks compliance.
- Optional: TPM-backed key (Windows TPM 2.0, macOS Secure Enclave, Linux TPM2). Default is keyring-backed; TPM is opt-in.

**Why now.** Enterprise pickup (a v2 audience) requires this; v1's lockfile alone is not auditable at runtime.

**Risks.** Key-management complexity. Mitigation: ship a default keyring-only mode; document TPM as an advanced path. Don't roll our own crypto — use `ring` / `ed25519-dalek`.

**Effort.** M (keyring tier); L (with TPM).

## 4.4 Threat-model deltas vs v1

| Threat | v1 mitigation | v2 mitigation |
|---|---|---|
| Malicious plugin reads user files | Process isolation + manifest enforcement at IPC | + OS sandbox profile blocks at syscall level |
| Compromised plugin attacks other plugins | Process boundary | + capability delegation tokens, no shared memory |
| Tampered plugin binary on disk | Lockfile sha256 check at install | + attestation at boot, signed by engine |
| Auditing what's running | Manual lockfile inspection | `carbon attest` produces a signed report |
| Privileged window XSS-equivalent | App-wide capability set | Per-window capability scoping |

## 4.5 Updater key rotation

**Goal.** The ed25519 updater root key can rotate without breaking installed clients.

**What ships.**
- `latest.json` carries a `keyring` field listing valid keys + transition windows.
- Clients accept signatures from any key whose validity window includes "now".
- `carbon signer rotate` generates a new key, cross-signs it with the current key, publishes the updated keyring.
- Old keys remain valid for 90 days post-rotation by default.

**Why now.** v1 ships a single root key — fine for week-1, dangerous for year-3.

**Risks.** Cross-sign window mismanagement. Mitigation: `carbon doctor` warns when the active key is within 30 days of expiry.

**Effort.** S.
