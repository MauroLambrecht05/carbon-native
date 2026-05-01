# 02 - Sandbox Architecture

## What it is

A sandbox in this document means a kernel-enforced reduction of a
process's authority below the ambient authority that POSIX or Win32
gives it by default. Capability tokens (see `01-capability-model.md`)
are an in-process discipline; they protect against bugs and limit
blast radius when a plugin behaves itself. Sandboxes protect against
a plugin or renderer that has been compromised - by a memory-safety
bug in a parser, by a malicious dependency, or by deliberate
malfeasance from the plugin author.

Carbon plugins are loaded as cdylibs in-process today. That choice is
defensible for v1 because process-local FFI is two orders of magnitude
cheaper than IPC, but it is incompatible with a serious threat model.
The recommended path is a tiered isolation model: trusted plugins stay
in-process with the capability discipline; untrusted plugins move to
a brokered sandboxed worker process.

## Threat model

The attacker is a plugin author, an attacker who compromised a plugin
author's signing key, or an attacker who reached arbitrary code
execution through a parser bug in a trusted plugin (image decode,
font, archive). The asset is everything the host process owns:
keys, network identity, the user's filesystem, other plugins, the
JS realm, the renderer's framebuffer.

The assumption being attacked is "the plugin will respect the
capability tokens we hand it." When the attacker has arbitrary code
execution, they will not.

## Why it changes the landscape

Electron renderer processes run with the chromium sandbox, which is
the gold standard - but they share the main process with Node, and
nodeIntegration historically defaulted on. Tauri runs the webview in
the platform's webview sandbox (WebView2 / WKWebView / WebKitGTK) and
plugins in-process; this is essentially what Carbon does today. Native
apps run with no sandbox at all.

Carbon's distinction is that it has the design freedom to ship
sandboxed plugin processes from day one, because plugin loading is
already a host-mediated operation and the IPC protocol is already
defined. Adding tier-2 isolation costs a process boundary on the
plugin side, which is exactly what the chromium and webkit teams
already do for orders of magnitude more code.

## Implementation in Carbon

### Tier 0: in-process, capability-only

The default. Trusted plugins shipped with the app. Capability tokens
enforced by the host SDK. No syscall mediation. Same model Carbon
SDK currently describes. Suitable for first-party plugins that
participate in the same audit as the host.

### Tier 1: in-process, hardened

Same as tier 0, plus:

- The plugin is loaded into a Job Object (Windows) or via
  `prctl(PR_SET_NO_NEW_PRIVS)` (Linux) before the entry symbol is
  called.
- The plugin's allocator is replaced by a hardened one (scudo or
  a Rust-side `mimalloc-secure` wrapper).
- A seccomp-bpf filter is applied to the calling thread that allows
  only the syscalls the plugin declared in its manifest. This is
  half-protection because syscalls in other host threads still work
  globally; it raises the bar without paying for a process boundary.

### Tier 2: out-of-process, sandboxed

The interesting tier. The plugin runs in a child process that:

1. Linux: `clone3()` into a new user, mount, and pid namespace; apply
   a Landlock ruleset that restricts filesystem access to the granted
   roots; apply a seccomp-bpf filter; drop all capabilities. Use
   `pivot_root` into an empty rootfs containing only the plugin
   binary and required libraries (or a single statically linked
   binary).
2. Windows: spawn with `CreateProcessAsUserW` under a restricted
   token built with `CreateRestrictedToken`, attach an AppContainer
   profile with no SIDs, set `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`,
   `JOB_OBJECT_LIMIT_BREAKAWAY_OK = 0`, and a process mitigation
   policy that disables Win32k for non-UI plugins.
3. macOS: `posix_spawn` into a sandbox-init profile compiled from the
   manifest; the profile is a Scheme-like S-expression and is the
   same mechanism `sandboxd` uses for first-party Apple processes.
   For network-only plugins, deny `(allow file*)` outright.

The IPC channel between the host and a tier-2 plugin uses the same
length-prefixed framed protocol that the TS↔host pipe uses, so
existing fuzzing and parser hardening applies on both sides. Handle
ids passed across the boundary are translated through a per-process
table; the plugin sees its own ids.

### Tier 3: hypervisor isolation

For plugins that decode untrusted bytes from the network (image, PDF,
archive parsers), tier 2 is still on a shared kernel. A bug like
DirtyPipe or DirtyCOW lets an attacker escape namespaces. Tier 3
runs the plugin inside a microVM:

- Linux: Firecracker or Cloud Hypervisor with a minimal kernel.
- macOS: Virtualization.framework with a virtio-vsock channel.
- Windows: Hyper-V isolated container, the model Edge uses for its
  Application Guard.

This is heavy - 50-200 MB RAM per plugin, 200-500 ms startup - but
appropriate for opening a PDF from an unknown email or a JPEG from a
malicious server. Reuse a single warm microVM with a known-good
filesystem snapshot; reset between calls.

### Tier 4: WebAssembly

Wasmtime with the component model. WASM is the only sandbox that
crosses platforms uniformly. Carbon already has a plugin ABI
contract; defining a WASM component variant is additive. The
trade-offs:

- Pro: Memory-safe by construction. Capability handles map naturally
  to component-model resources. No syscall surface.
- Pro: 10-30x faster startup than a process or VM.
- Con: ~1.5-3x slower than native for compute-heavy code.
- Con: No GPU access, no DMA, no shared memory. Hard for plugins
  that decode pixels at speed.
- Con: Spectre mitigations in Wasmtime are real but not free; the
  perf gap widens with `--cranelift-flag enable-pcc`.

Use WASM as the default tier for plugins that do not need raw OS
APIs. Document it as `isolation = "wasm"` in plugin.toml.

## Costs

| Tier | Per-call latency | Memory overhead | Throughput |
|---|---|---|---|
| 0 in-process | ~50 ns (vtable + cap check) | 0 | full |
| 1 hardened | ~80 ns | small | full |
| 2 process | 5-20 us | 5-30 MB | ~70-90% of native |
| 3 microVM | 50-200 us | 50-200 MB | ~70-95% of native |
| 4 WASM | 200-1000 ns | 1-5 MB | ~30-60% of native |

The numbers move with batching. Tier 2 looks expensive at 5 us per
call but a plugin that emits 60 events per second pays 300 us per
second, which is 0.03% of one core.

## Failure modes

- Tier 2 namespace escapes: real, ongoing. Use seccomp + Landlock +
  user-namespaces stacked; do not rely on any one alone.
- Tier 2 IPC parser bugs: the parser is now a security boundary.
  Fuzz it like Chromium fuzzes mojo. (See `06-ipc-protocol-security.md`.)
- Tier 3 hypervisor escapes: rare but real (CVE-2018-12126 family,
  CVE-2024-0193 series). Keep the kernel minimal; treat the host's
  KVM/HVF/Hyper-V as a security boundary that gets patched aggressively.
- Tier 4 spectre: even with PCC, hostile WASM can read host memory in
  the same address space. Use thread-per-instance and process-per-tenant
  if you ever multiplex multiple users in one host.
- Plugin-author downgrade: a plugin marked `tier = "wasm"` should not
  be relaxable to `tier = "process"` by the app developer without a
  permission re-prompt. Make it a manifest assertion that the plugin
  itself signs.

## Prior art

- *Chromium sandbox* - the canonical reference. Per-platform docs in
  `chromium/src/sandbox/`. Got right: brokered access to almost
  everything; multiple tiers; treats the renderer parser as hostile.
  Got wrong: complex, hard to reason about, leaks have happened.
- *Capsicum* - already covered. The shape Carbon's tier 1 should
  approximate.
- *Pledge / Unveil (OpenBSD)* - whitelist syscalls and filesystem
  paths from inside the program. Cooperative; trusts the program.
  Carbon's tier 1 is essentially this.
- *Landlock* (Linux 5.13+) - per-process filesystem ACLs that cannot
  be relaxed. Use for tier 2 fs scoping. Got right: composable;
  no privilege required to install. Got wrong: only fs and
  network-bind in 6.7+.
- *seccomp-bpf* - install BPF filter, syscall denied. The substrate
  for Chromium's Linux sandbox. Got right: kernel-enforced. Got
  wrong: BPF programs are tedious; need libseccomp or a generator.
- *AppContainer + Restricted Tokens* (Windows) - the Windows analog;
  Edge uses it for renderers. The DACL model is byzantine but works.
- *App Sandbox + Endpoint Security* (macOS) - sandbox-init profiles
  in `/System/Library/Sandbox/Profiles`; ESF for runtime monitoring.
  Mac App Store mandates app sandbox. Use the same profile language.
- *Firecracker* - AWS Lambda's sandbox. ~125ms cold start, minimal
  attack surface. Carbon should consider it for tier 3 on Linux.
- *gVisor* - userspace kernel, syscall interposition. Slower than
  Firecracker but no virtualisation requirement. Possible tier 2.5.
- *Wasmtime + WASI* - production-grade WASM with the component model.
  Carbon's tier 4. The Bytecode Alliance's preview2 surface is the
  one to target.
- *iOS App Sandbox* - container directory + entitlements; no
  in-process tier. The model Carbon's package boundary should match.

## Concrete recommendations

1. Define `isolation` in plugin.toml: `none | hardened | process |
   microvm | wasm`. Default is `hardened` for v1.
2. Implement tier 4 (WASM) before tier 3 (microVM); it pays back
   sooner across more platforms.
3. Make the IPC layer transport-agnostic so the same protocol works
   across in-process, process, and microVM channels.
4. Treat the parser on the host side of the tier-2 IPC as a hostile
   boundary; fuzz it continuously.
5. Ship a `carbon plugin verify --isolation` CLI that reports the
   actual tier a plugin will run at and warns if a plugin requests
   broader isolation than its capability set justifies.
