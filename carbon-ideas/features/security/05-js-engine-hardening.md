# 05 - JS Engine Hardening (rQuickJS)

## What it is

Carbon runs app code on rQuickJS, a Rust binding around Fabrice
Bellard's QuickJS. QuickJS is small (~210 KB compiled), tree-walking
+ bytecode VM, no JIT. It is the right choice for a security-conscious
embed because its attack surface is roughly two orders of magnitude
smaller than V8's: no JIT means no spectre-via-JIT-leak primitive, no
WebAssembly module compilation, no shared-array-buffer-induced
spectre, no concurrent GC bugs.

That said, QuickJS still has CVEs (CVE-2023-46714 in proxy handling,
CVE-2024-33263 in QuickJS NG, several `Date` parser bugs). And the
host APIs that Carbon exposes from Rust into JS are the place where
Carbon-specific bugs land. This document covers both halves.

## Threat model

Two attackers: (1) untrusted JS code running in the app realm
(injected via XSS-equivalent through a server response, a malicious
plugin reply, a third-party module loaded at runtime); (2) the JS
running the app itself, treated as if compromised (because the
attacker may have walked through a buggy parser to get there).

The asset is the host process: every cap handle the realm holds, the
host's memory, every other realm in the same process. The
assumption attacked is "the realm boundary is a security boundary."
By default in V8 and SpiderMonkey, it is not (cross-realm reads via
the prototype chain, primordial pollution, getter side effects on
internal slots). QuickJS is closer to safe by virtue of being
simpler, but Carbon must verify, not trust.

## Why it changes the landscape

Electron exposes Node's whole API to renderers via context isolation
+ contextBridge - which works when set up correctly and disasters when
not. Tauri exposes a curated `invoke` surface; the JS sees only
JSON-typed RPC. Carbon's DSL already pushes toward the Tauri model:
`native fn` becomes a typed wrapper that the JS realm cannot bypass
because there is no `eval`-able way to construct one.

Going further: freeze every primordial, remove `eval` and `Function`
in production, ship bytecode-only modules, refuse to parse JS source
at runtime.

## Implementation in Carbon

### Bytecode-only loader

QuickJS supports compiling JS to bytecode (`qjsc -c`) and loading
that bytecode at runtime. In production:

- Babel pipeline emits `.js`, then `qjsc -e` produces bytecode.
- Bytecode is signed with the app signing key (see
  `08-code-signing-and-boot.md`).
- Runtime refuses to parse `.js` source; the QuickJS source-loader is
  removed at compile time (`-DCONFIG_BIGNUM=0 -DCONFIG_VERSION=...`)
  with a custom build flag that disables `JS_Eval` for source.
- The host calls `JS_ReadObject` directly with the verified bytecode
  bytes.

Effect: an attacker who reaches a string-injection primitive (e.g.
through a logging path) cannot upgrade to code execution because
there is no path from string -> bytecode at runtime.

### Frozen primordials (SES-style)

Secure ECMAScript (SES) is Agoric's hardened JS environment. Core
ideas: every built-in is frozen so that a malicious module cannot
modify `Array.prototype.map` to spy on every iteration; `eval` and
`Function` are removed; the realm is a Compartment with explicit
`globalThis`.

Implementation steps in QuickJS:

1. Walk every prototype: `Object.prototype`, `Function.prototype`,
   `Array.prototype`, `String.prototype`, `Number.prototype`, `Map.prototype`,
   `Set.prototype`, `Promise.prototype`, `Iterator.prototype`,
   `RegExp.prototype`, `Error.prototype`. Apply
   `Object.freeze` after stripping any setters that would have side
   effects.
2. Replace `globalThis` with a per-realm proxy that exposes only the
   approved capability handles.
3. Remove `eval`, `Function`, `AsyncFunction`, `GeneratorFunction`
   from the realm. Forbid `with`. Forbid `import()` of arbitrary
   strings (only the bundle's pre-resolved module map).
4. Replace `Math.random` with a CSPRNG-backed implementation; the
   default xorshift used in some QuickJS builds is predictable.
5. Cap `Date.now()` resolution to the platform clock or, in
   high-security realms, to 1ms (see `15-side-channels.md`).

### Resource limits

QuickJS exposes:

- `JS_SetMemoryLimit` - hard cap on heap.
- `JS_SetMaxStackSize` - C stack guard.
- `JS_SetGCThreshold` - GC pressure threshold.
- `JS_SetInterruptHandler` - polled at every backward jump and
  function entry; lets the host preempt a runaway script.

Configure all four per realm:

```rust
let runtime = rquickjs::Runtime::new()?;
runtime.set_memory_limit(64 * 1024 * 1024); // 64 MiB
runtime.set_max_stack_size(1 * 1024 * 1024); // 1 MiB
runtime.set_gc_threshold(8 * 1024 * 1024);
runtime.set_interrupt_handler(Some(Box::new(move || {
    deadline.elapsed() >= budget
})));
```

The interrupt handler enforces a per-call deadline (10ms for UI-thread
JS, longer for worker JS); over-budget calls return an Error to the
caller and emit a telemetry event.

### Removing dangerous host APIs

Audit every binding the Rust host installs into JS:

- No `console.log` that takes arbitrary host paths (use a tracing
  bridge that strips paths).
- No `fetch` in the global scope - `fetch` lives behind a capability
  handle returned from `net.client(scope_token)`.
- No `process` global. No `globalThis.require`. No `__proto__`
  setter on the realm globalThis.
- No timing APIs precise enough for cache-side-channel attacks
  (`performance.now()` rounded to 1 ms; no SAB-derived clock).

### Module isolation

Every plugin's reply, every dynamic import, every untrusted module
loads into a *new realm* (QuickJS context) with its own globalThis,
its own primordials, its own memory limit. The host bridges across
realms by serialising via the IPC value model; objects do not flow
unmediated. This is the SES Compartment shape.

Per-realm overhead in QuickJS is small (~1-2 MB per realm). Worth
the cost for any JS that runs untrusted bytes.

### Bytecode verification

QuickJS bytecode is not a security boundary by default; a malformed
`atom` table can crash or corrupt. Solutions:

1. Ship only bytecode produced by the Carbon build (signed).
2. On load, verify the signature before `JS_ReadObject`.
3. Run `JS_ReadObject` with the `JS_READ_OBJ_BYTECODE` flag and
   reject anything else.
4. Fuzz `JS_ReadObject` with libfuzzer; treat parser bugs there as
   security-critical.

### Structured clone semantics for IPC

The IPC layer carries MessagePack values. The JS-side decoder
should match the HTML structured-clone algorithm: typed arrays cloned
as new typed arrays, no host-object aliasing across realms, no
function passing. Forbid `__proto__` keys in incoming objects (they
get rewritten to a property name, not the prototype slot).

### Realms / Compartments

Track the TC39 Compartments / Realms proposals; the SES shim works
on QuickJS today. Adopt the Agoric `ses` lockdown wholesale for the
app realm; review every divergence.

### eval policy

In production, `eval` and `Function` constructors are absent. In
development builds, they are gated behind a build flag and emit a
prominent warning at runtime. Some debuggers (the devtools console)
need eval; treat that as a separate trusted realm with no app
authority.

## Costs

- Bytecode-only loader: no perf cost (faster startup, in fact).
  Build pipeline cost.
- Frozen primordials: ~1-3% perf cost from frozen prototype lookups
  becoming non-cacheable in some cases. SES tolerates this.
- Interrupt handler: 1-2% from polling.
- Per-realm overhead: 1-2 MB per realm; constant.

Total runtime overhead for the full set: under 5%. Worth it.

## Failure modes

- A binding that takes a closure from JS and stores it on the Rust
  side creates a longer-lived reference than the realm; if the realm
  is torn down the closure points at freed memory. Mitigation:
  track every JS->Rust closure with a realm tag; refuse calls into
  a closed realm.
- A capability handle leaks across realms via a shared object.
  Mitigation: handles carry their realm id; the host rejects use
  from the wrong realm.
- A worker realm starts up with `JS_NewRuntime` defaults rather than
  the hardened defaults. Mitigation: a single `harden_realm()`
  helper in the host; refuse to expose raw rquickjs `Runtime` to
  application code.
- QuickJS bytecode parser bug exploited via signed-but-malformed
  bytecode (impossible if the signing chain is intact, but still
  worth fuzzing).

## Prior art

- *Agoric SES* - the production reference for hardened JS. Lockdown,
  Compartments, frozen primordials. Used by MetaMask Snaps for
  exactly this threat model.
- *V8 isolates* - the canonical realm boundary; not a security
  boundary by themselves but the substrate Cloudflare Workers builds
  on top of. Spectre mitigations there are public reading.
- *MetaMask Snaps* - SES + Compartments shipping in production with
  third-party untrusted JS plugins. The closest direct analogue.
- *Deno's permission model* - allowlist of host APIs at runtime.
  Carbon's DSL is a typed superset.
- *QuickJS's own usage in embedded* - plenty of CVE history; Bellard
  has been responsive. The `quickjs-ng` fork is more actively
  maintained as of 2025; consider switching.
- *Closure compiler / Rollup tree shaking* - removes dead host APIs
  before they reach the bytecode.
- *Realms shim and ECMA-262 Compartments draft* - the TC39 work to
  standardise this model.

## Concrete recommendations

1. Ship bytecode-only in production; no source loader linked.
2. Apply SES-style lockdown to every realm at creation time.
3. Set memory, stack, GC, and interrupt limits on every realm
   from a central hardening helper; forbid raw `Runtime::new()`
   in app code.
4. Move every host binding behind a capability handle obtained from
   the host - no ambient globals.
5. Cap `performance.now()` resolution; do not expose SAB; replace
   `Math.random` with the host CSPRNG.
