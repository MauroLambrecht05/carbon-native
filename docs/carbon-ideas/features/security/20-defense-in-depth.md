# 20 - Defense in Depth

## What it is

Defense in depth is the practice of designing systems so that no single
failure compromises the whole. Every attack chains: an attacker who
controls a malicious npm dep does not directly own your filesystem;
they own a build artefact that ends up running with whatever privilege
the host gives it, which then has to find a way to reach disk, network,
or memory it cares about. Each step is a hop. Layered defences ensure
that breaking one layer does not collapse the rest.

This document walks the kill-chain for the most realistic attacks
against Carbon and identifies, at each step, which layer is supposed to
break the chain. Where two layers nominally cover the same step, that
is good — the inner layer is what saves you when the outer one fails.

## The eight-step kill chain template

Most attacks against an app follow one of these shapes:

1. **Initial code injection** — get the attacker's code running in
   *some* context within the target.
2. **Privilege escalation within the app** — escape the sandbox, the
   plugin boundary, the JS realm, or the renderer process.
3. **Persistence** — survive a restart.
4. **Lateral movement** — reach data, network, or other processes the
   attacker did not start with.
5. **Exfiltration** — get the data out.
6. **Anti-forensics** — hide the activity.
7. **Re-infection** — close the loop on update or relaunch.
8. **Monetisation** — the attacker's actual goal: ransomware, data
   sale, supply-chain pivot.

Carbon's job is to make as many of these steps as possible into
either dead ends or visible alarms.

## Scenario A: Malicious npm dependency

A first-degree dep gets compromised (or a ten-degree transitive). Real
example: `event-stream` (2018), `node-ipc` (2022), `xz` (2024). The
attacker code runs at build or run time inside the Carbon app's JS
realm.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (initial) | Code runs in JS realm during build/dev | `cargo-deny` blocks unvetted; lockfile hash-pinning; reproducible builds; SLSA L3 |
| 2 (priv-esc) | JS realm reaches host APIs | Frozen primordials; no ambient `process`/`fs`; capability-typed bridge — every call goes through a permission check |
| 3 (persist) | Drop a payload in `~/.config/Carbon` | App config is content-addressed and hash-validated on load; foreign files are ignored |
| 4 (lateral) | Read user files | No `fs:read` capability granted to JS by default; capability lockfile is part of signed manifest |
| 5 (exfil) | HTTP exfil | No `net` capability by default; egress allowlist in manifest; outbound to non-allowlisted hosts blocked at process level |
| 6 (anti-forensic) | Wipe local logs | Log rotation goes through host, not JS; logs are append-only on disk |
| 7 (re-infect) | Update channel | TUF root keys offline; threshold-signed metadata; reproducible builds let the public detect a divergent build |

**Layer that ultimately saves you**: the capability lockfile. If
`fs:read` and `net` are not declared, the dep cannot exfiltrate
even if every other layer fails. This is the one defence with no
escape hatch.

## Scenario B: Malicious plugin (signed by author, not malicious by Carbon)

A plugin author distributes a useful plugin. Three months later they
ship an update that does something nasty. Real example: every browser
extension store ever.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (initial) | Plugin loads as cdylib | Plugin runs in a sandboxed process tier; in-process tier reserved for system plugins by Carbon team |
| 2 (priv-esc) | Plugin tries to read host memory | Out-of-process; seccomp-bpf / AppContainer / sandbox-init filter blocks `ptrace`, `process_vm_readv`, etc. |
| 3 (persist) | Plugin writes to `~/.config` | Plugin sees a per-plugin chroot/jail; cannot write outside its sandbox dir |
| 4 (lateral) | Plugin asks for new capabilities | Capability changes require explicit user consent at install time; downgrade-only without a new prompt |
| 5 (exfil) | Network call | Plugin's `net` capability scoped to manifest-declared hosts |
| 6 (anti-forensic) | Plugin tampers with logs | Logs are host-mediated; plugin cannot reach the log file |
| 7 (re-infect) | Plugin update | Plugin update channel uses TUF; user sees a diff of capabilities for every update |
| 8 (monetise) | Steal credentials | Credentials are in the OS keystore; plugin needs `keystore` capability and user consent per item |

**Layer that ultimately saves you**: out-of-process sandboxing with
capability-mediated brokered IPC. Even with full code execution in the
plugin tier, the attacker is in a hole they cannot dig out of.

## Scenario C: Compromised update server

Carbon's update server is compromised (or a CDN in front of it). The
attacker can substitute binaries.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (initial) | Serve modified binary | TUF metadata signed offline by threshold-of-N keys; the server has none of them |
| 2 (priv-esc) | Forge metadata | Same; the server cannot mint a valid root |
| 3 (persist) | Roll back to known-vulnerable version | Anti-rollback counter in TPM/SE NVRAM; monotonic in metadata |
| 4 (alarm) | Wait quietly | Reproducible builds + a transparency log: third parties detect divergence |
| 5 (compromise) | If keys also leaked | Key rotation procedure rebuilds trust from a published process |

**Layer that ultimately saves you**: offline root keys held by people
in different jurisdictions. The server compromise is contained to a
denial of service.

## Scenario D: Malicious app developer

The developer of an app *built on Carbon* is themselves the attacker.
They publish a malicious app to a marketplace.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (initial) | Ship a malicious app | App declares capabilities in manifest; user sees them at install |
| 2 (priv-esc) | Try to escalate at runtime | Runtime enforces capability lockfile; no mechanism exists to escalate |
| 3 (persist) | Read other Carbon apps' data | Per-app sandbox; no shared filesystem visibility between apps |
| 4 (lateral) | Read OS-level data | Carbon process inherits OS sandbox (App Sandbox on macOS, AppContainer on Windows, bubblewrap or systemd-namespace on Linux) |
| 5 (exfil) | Network | App's `net` capability inspected at install |
| 8 (monetise) | Whatever they declared | The user agreed at install; Carbon can't prevent informed harm. But the consent screen is *honest* because the manifest cannot be lied about at runtime. |

**Layer that ultimately saves you**: honest manifests. The user gives
informed consent or doesn't install. Carbon's contribution is that the
manifest is a hard runtime contract, not marketing copy.

## Scenario E: Stolen device

The user's laptop is stolen. The attacker has physical access.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (initial) | Power up | Full-disk encryption (assumed; not Carbon's job but encouraged by docs) |
| 2 (filesystem) | Boot from external | OS Secure Boot blocks; FDE blocks |
| 3 (memory) | Cold-boot attack | Hardware-rooted keys never leave SE/TPM; attacker gets ciphertext only |
| 4 (login bypass) | Try empty password | Carbon-stored secrets gated on `kSecAttrAccessibleWhenUnlocked...`/equiv — require the OS login |
| 5 (sustained) | Long-term offline analysis | Argon2id KDF parameters tuned for current hardware; per-app salt prevents cross-target precomputation |

**Layer that ultimately saves you**: hardware-bound storage. Secrets
that can only be decrypted by a key that lives in the SE/TPM are gone
when the device is locked.

## Scenario F: Network MitM with rogue CA

A rogue CA in the OS trust store, or a captive-portal-style downgrade
attack on TLS.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (initial) | TLS MitM with rogue cert | Cert pinning to known operator certs for update channel and telemetry |
| 2 (downgrade) | Force TLS 1.0 | Carbon refuses anything below TLS 1.3; FIPS-compliant cipher suite list |
| 3 (replay) | Replay a captured 0-RTT request | 0-RTT disabled for state-changing requests; replay nonce window |
| 4 (DNS poisoning) | Resolve update.carbon.io to attacker | DoH/DoT for sensitive lookups; verify against pinned IPs as fallback |

**Layer that ultimately saves you**: cert pinning combined with
content signing. Even if the transport is broken, the artefacts are
signed offline; the attacker has nothing to substitute.

## Scenario G: Compromised build machine

The CI runner that builds Carbon's release artefacts is owned. The
attacker can inject code at build time.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (build inject) | Modify rustc invocation | Reproducible builds: a public verifier rebuilds from source and confirms hash match |
| 2 (sign) | Sign the malicious binary | Build machine cannot reach signing keys; signing happens on a separate, harder-to-compromise air-gapped box |
| 3 (publish) | Push to update channel | Push requires threshold of human signers in addition to the build artefact |
| 4 (alarm) | Hope no one notices | Sigstore Rekor public log + transparency monitor catches divergent signatures |

**Layer that ultimately saves you**: separation of build, sign, and
publish, with reproducible build verification.

## Scenario H: Side-channel attacker

A co-tenant process on the same hardware tries to extract secrets via
microarchitectural side-channels.

| Step | Attacker action | Carbon defence |
|---|---|---|
| 1 (timer) | Use `performance.now()` for cycle-grade timing | Timer rounded to 1 ms; SharedArrayBuffer not exposed |
| 2 (Spectre) | Train BPU to leak host memory | OS-level mitigations (eIBRS, retpoline) + IBPB on context switch |
| 3 (cache) | Flush+Reload on shared library | Critical crypto in constant-time impls; no data-dependent branches in cipher core |
| 4 (Rowhammer) | Hammer adjacent rows | Out of Carbon's hands; mitigated by ECC and TRR in firmware |

**Layer that ultimately saves you**: constant-time crypto plus the
OS's microarchitectural mitigations. Carbon's contribution is to
deny the attacker a precise timer and to use libraries with proven
constant-time implementations (ring, RustCrypto with `subtle`).

## Cross-scenario observations

A handful of mitigations show up in nearly every scenario as
load-bearing:

1. **Capability lockfile** (every scenario). Without declared
   capabilities, the attacker cannot exfiltrate, write, or persist.
2. **Out-of-process plugin sandboxing** (B, indirectly A and D).
   Single biggest mitigation against malicious or buggy plugins.
3. **TUF-rooted update metadata** (C, G). Single biggest mitigation
   against supply-chain compromise.
4. **Hardware-rooted secrets** (E, B). Single biggest mitigation
   against device theft and post-compromise data extraction.
5. **Cert pinning + content signing** (F, C). Single biggest
   mitigation against network-position attackers.

Notice the asymmetry: each defence covers many scenarios, while each
scenario depends on several defences. That's the geometry of defence
in depth working correctly. When one layer fails, the others remain.

## When a defence is theatre

Some defences look reassuring but cover nothing real:

- **Anti-debug**. Doesn't stop a real attacker; trips on real users
  with real debuggers. Skip.
- **String-table obfuscation**. The attacker reads the disassembly,
  not the strings. Skip.
- **Application-level integrity timers**. A debugger pauses them.
  Skip.
- **Custom crypto**. Always wrong. Skip.

If a defence does not appear in the scenario tables above, ask whether
it is covering an attack you actually face.
