# Carbon Security Dossier

A research and design document for the Carbon native-app framework. The
goal is concrete: ship the most defensible cross-platform native shell
that has been tried in public. The dossier is divided into a long-form
landscape (Part A) and a 200-item checklist (Part B). Read the index,
then jump to whichever document matches the question you are holding.

## Contents

| File | One-line summary |
|---|---|
| `00-index.md` | This file. Index plus executive summary. |
| `01-capability-model.md` | Object capabilities all the way down — files, sockets, plugins, IPC channels — and the design decisions where it stops. |
| `02-sandbox-architecture.md` | Multi-tier plugin and renderer isolation across Linux, Windows, macOS, plus WASM and hypervisor tiers. |
| `03-memory-safety.md` | Hardware and OS-level memory mitigations beyond Rust: MTE, PAC, CET, CFG, ShadowStacks, ASLR, hardened allocators, GWP-ASan, W^X. |
| `04-supply-chain.md` | SLSA, Sigstore, reproducible builds, dependency pinning, vendoring policy, plugin signing, TUF for updates, asset hash trees. |
| `05-js-engine-hardening.md` | rQuickJS attack surface, bytecode verification, frozen primordials, deterministic execution, removing dangerous host APIs. |
| `06-ipc-protocol-security.md` | Authenticated framed IPC, replay protection, canonical encoding, capability-passing handles, fuzzing the parser. |
| `07-plugin-abi-security.md` | Versioning, signing, in-process vs out-of-process, capability handles, defense against malicious or buggy plugins. |
| `08-code-signing-and-boot.md` | At-rest verification, runtime re-verification, anti-rollback counters, secure boot integration, notarisation. |
| `09-hardware-secrets.md` | Secure Enclave, TPM 2.0, TEE, SGX/TDX, Keychain, Windows Hello, Android Keystore, when to use which. |
| `10-network-security.md` | Mandatory TLS 1.3, pinning with rotation, CT, DoH/DoT, QUIC 0-RTT caveats, mTLS for plugin and update channels. |
| `11-storage-encryption.md` | At-rest with OS-bound keys, FDE assumptions, per-app keys, key rotation, secure deletion, anti-forensics tradeoffs. |
| `12-update-mechanism.md` | TUF, signed deltas, anti-rollback, kill-switch revocation, recovery path, staged rollouts. |
| `13-renderer-security.md` | Skia attack surface, image and font and path parsers, GPU drivers, shader validation, GPU process isolation. |
| `14-worker-thread-isolation.md` | Worker fn boundary, message passing semantics, no shared state, scheduler-level isolation, deadline enforcement. |
| `15-side-channels.md` | Spectre/Meltdown family, timing, cache attacks, Rowhammer, RAMBleed, what to actually do. |
| `16-formal-verification.md` | seL4-style core, TLA+ models, type-level capability proofs, EverParse, HACL*, fiat-crypto, where the cost is worth it. |
| `17-anti-tampering-attestation.md` | Real attestation via TPM and Secure Enclave; why most anti-debug is theater; remote attestation flows. |
| `18-telemetry-privacy.md` | Off by default, opt-in with cryptographic anonymity, differential privacy, k-anonymous bucket reporting. |
| `19-secrets-handling.md` | secretmem and memfd_secret, zeroizing buffers, never in env or logs, hardware-backed keystores, Secret<T>. |
| `20-defense-in-depth.md` | What a complete kill chain looks like and what mitigations break it at each step. |
| `21-threat-models.md` | Eight specific actors enumerated separately: malicious plugin, dep, update server, local user, app dev, stolen device, network, build. |
| `99-200-smaller-items.md` | Two hundred concrete items grouped by category. |

## Executive summary

Carbon's security posture should be derived from one decision: trust
nothing that is not statically declared, signed, and minimally
privileged at the moment of use. Every other document in this dossier
follows from that.

The threat landscape facing a native shell in 2026 is dominated by
three classes of attacker. First, the supply-chain attacker: a
compromised npm package, a typosquat, a leftpad that the developer
imported six dependencies deep. Second, the malicious plugin author:
distribution platforms make it cheap to ship something that runs as the
user and has permission to read your home directory. Third, the
network-position attacker: hostile networks, malicious CDNs, and the
occasional state actor with a CA in their pocket. Carbon must defend
against all three by default.

The recommended posture is opinionated. The host is written in Rust
with `unsafe` allowlisted and reviewed line by line; clippy denies
broad classes of foot-guns and `cargo-deny` blocks unvetted licences
and yanked crates. Plugins load as signed cdylibs, but the long-term
ambition is out-of-process tier-2 isolation gated by capability handles
that the host hands out and revokes. The JS layer runs on rQuickJS
with frozen primordials, no Date.now-grade timers exposed to untrusted
realms, and bytecode pre-compiled and signed so the runtime never
parses textual JS at startup. The IPC wire is length-prefixed
MessagePack with a strict canonical decoder, an authentication tag on
every frame after handshake, and capability tokens passed by handle id
rather than by name. Updates are TUF-style metadata-rooted with five
keys minimum and an offline root, and binaries are reproducibly built
so an attacker who controls the build machine cannot ship something
the public cannot detect.

The five investments that pay back fastest, ranked by leverage:

1. Strict capability lockfile, runtime-enforced in Rust.
2. Frozen-primordials JS realms with no ambient authority.
3. Signed plugins with TUF-rooted update metadata and reproducible
   builds gated in CI.
4. Out-of-process plugin tier with seccomp-bpf, AppContainer, and
   sandbox-init profiles for plugins marked `isolation = "strict"`.
5. Hardware-backed secrets via Keychain, Windows Hello, and the
   Linux secrets store, never the filesystem.

Everything else is layering. Read on.
