# 15 - Side Channels

## What it is

Side-channel attacks extract data through observable side effects of
computation rather than through the explicit data flow. Timing,
cache state, branch predictor state, power, electromagnetic
emissions, fan noise. For Carbon, the relevant subset is: timing
attacks, cache attacks, microarchitectural attacks (Spectre,
Meltdown, MDS, ZenBleed), Rowhammer/RAMBleed-class faults, and the
JS-engine variants of all the above.

## Threat model

- **Co-resident process attacker**: another process on the same
  machine reading Carbon's secret material via L3 cache or LLC
  side-channels.
- **JS-running attacker** (untrusted plugin or untrusted JS in the
  app realm): trying to derive Carbon's host memory contents by
  measuring its own behaviour.
- **Network attacker**: timing the server's response to infer
  state. (Less in scope here; see crypto recommendations below.)
- **Local attacker with physical access**: power/EM analysis.
  Out of scope for a desktop app.

## What changes the landscape

Browser JS engines have spent a decade hardening against Spectre.
QuickJS, with no JIT, sidesteps the most prolific class of attacks
(Spectre v1 inside generated code). It does not sidestep them
entirely - any JS engine that exposes high-resolution timers and
shared mutable state can be coerced into a gadget.

A native desktop app that takes side-channels seriously is rare.
Carbon should be one.

## Implementation in Carbon

### Spectre family in the JS realm

QuickJS has no JIT. Spectre v1 and v2 in the engine itself are
absent. What remains:

- **High-res timers**: `performance.now()` rounded to 1 ms. No
  `SharedArrayBuffer` exposed to untrusted realms (which would let
  an attacker build their own timer via a counting thread). Round
  `Date.now()` similarly for high-security realms.
- **Cross-thread coercion**: workers can be used to build a counter
  if they share state. Carbon's worker fn forbids shared state
  except via explicit transfers; this closes the obvious gadget.
- **Branch predictor state**: untrusted JS that runs the host's hot
  paths could prime the BPU before the host runs sensitive code.
  Mitigation: IBPB / IBRS on context switches when the kernel
  exposes it; the OS handles this when STIBP / Retpoline / eIBRS
  are configured. Verify at startup.

### Spectre family in the host

Rust code compiled with LLVM benefits from upstream Spectre
mitigations:

- `-Z mitigate-spectre=v1` (nightly) for SLH (speculative load
  hardening) on indirect branches in security-sensitive functions.
- `target-cpu` with the appropriate SSBD flags.

For specific gadgets (a function that compares user input to a
secret), use constant-time techniques regardless of compiler
mitigations.

### Constant-time crypto and comparisons

Every comparison of secret bytes is constant-time:

- `subtle::ConstantTimeEq` for byte equality.
- `ring`, `RustCrypto`, or `aws-lc-rs` for primitives; never roll
  your own.
- HMAC for MACs, never raw hashes; HMAC has a constant-time tag
  comparison built into the verify path.

Forbid `[u8].iter().eq(other)` for secret data; lint with a custom
clippy rule.

### Cache attacks

Last-level cache attacks (PRIME+PROBE, FLUSH+RELOAD) read across
processes. Mitigations:

- Avoid data-dependent memory accesses on secret-key paths. Crypto
  primitives in `aws-lc-rs` (AES-NI), `ring` are designed for
  constant-time access patterns.
- Allocate sensitive buffers from `memfd_secret` (Linux 5.14+) where
  available - the kernel excludes them from page caching shared
  with other processes.
- For workloads where attacker code might execute alongside (tier 0
  plugins, JS), avoid concurrent execution with secret-handling
  code. Sequence sensitive operations.

### Rowhammer and RAMBleed

Bit flips in DRAM induced by repeated row activations. ECC RAM and
DDR5 mitigations help; rowhammer-resistant kernels (limited deploy)
help; user-mode mitigations (memory-allocation patterns) are real
but expensive.

For Carbon: do not over-rotate. Rowhammer requires hours of attacker
work, very controlled access. Document the threat, recommend ECC
where feasible, do not contort the runtime to mitigate.

### MDS / ZombieLoad / RIDL / Fallout

Microarchitectural data sampling. The kernel mitigates with MDS
clears on context switch when configured. Verify at startup that
the kernel is mitigation-on (`/sys/devices/system/cpu/vulnerabilities/mds`
on Linux; equivalent on Windows). Surface the result; refuse high-
security flows on known-vulnerable, mitigation-off configurations.

### Timing attacks on the IPC

The IPC path's reply latency can leak whether a capability check
hit or missed. Mitigation: perform the cap check after the work
that would have been done if the cap were granted, or at minimum
add a constant base delay so the timing is uniform.

For high-stakes auth flows, use a constant-time discrimination
pattern: compute both branches, select the result via constant-time
choose.

### Speculative store bypass and SSBD

Enabled at kernel level. Verify with `prctl(PR_GET_SPECULATION_CTRL)`
on Linux at startup; refuse to start sensitive workloads on
mis-configured systems.

### Power and EM

Out of scope for a desktop app. Document.

## Costs

- Constant-time primitives: marginal perf cost.
- Timer rounding: small UX impact (animations are fine at 60Hz
  granularity).
- Avoiding shared mutable state: already a Carbon design choice.
- Cache flushes / IBPB: kernel cost on context switch; not Carbon's.

## Failure modes

- A library that introduces a non-constant-time comparison via a
  dependency upgrade. Mitigation: lint, audit, fuzz.
- A clever SAB-equivalent built from worker postMessage timing.
  Mitigation: bound message delivery latency; randomise.
- A spectre gadget in plugin C code that the host inadvertently
  exposes. Mitigation: tier-2 isolation for any plugin that handles
  attacker-controlled bytes near host secrets.

## Prior art

- *Spectre / Meltdown / MDS papers* (2018+).
- *Chromium's site isolation + cross-origin-isolation* - the
  production response to Spectre.
- *V8's Spectre mitigations* + the SAB lockdown post-Spectre.
- *Fuchsia's per-process address-space separation* - eliminates one
  whole gadget class.
- *seL4's verified non-interference* - the formal counterpart.
- *aws-lc-rs / ring / RustCrypto* - constant-time crypto.
- *Rowhammer and RAMBleed papers* - Kim et al., Kwong et al.
- *Bleichenbacher / Lucky 13 / DROWN* - network timing attacks on
  TLS implementations; reason for `aws-lc-rs` over hand-rolled.

## Concrete recommendations

1. Round `performance.now()` to 1 ms in all realms; do not expose
   SAB; do not allow shared mutable memory across worker realms.
2. Use `subtle::ConstantTimeEq` for every secret comparison; lint
   for naked equality on secret types.
3. Use `aws-lc-rs` or `ring` for crypto; never roll your own.
4. Allocate sensitive buffers via `memfd_secret` when available;
   document the macOS/Windows degradation.
5. Detect kernel mitigation state at startup; surface in the
   security UI.
