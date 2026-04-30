# 07 - Plugin ABI Security

## What it is

Carbon plugins are cdylib shared libraries with one exported symbol,
`carbon_plugin_entry`. The host loads them via `LoadLibraryW` /
`dlopen`, calls the entry, and routes via the populated v-table. The
plugin runs at the host's privilege; today there is no isolation.

This document is about the contract itself: how to design the ABI so
that loading, calling, hot-reloading, and unloading do not become
exploitation primitives. Sandboxing the plugin process is in
`02-sandbox-architecture.md`.

## Threat model

Three attackers:

1. **Malicious plugin**: signed by an attacker who controls a
   distribution channel or compromised a publisher. Goal: arbitrary
   code execution at host privilege. In tier 0/1, the ABI itself
   must minimise the leverage; in tier 2/3, the ABI is the only
   communication channel and must be hardened.
2. **Buggy plugin**: well-intentioned, has a memory bug. Goal: do
   not let it scribble on host state.
3. **Plugin replacement attacker**: writes a `.dll` to the user's
   plugin directory. Goal: get loaded next time.

## Why it changes the landscape

Tauri plugins compile into the host binary; there is no runtime load.
Electron native modules are Node addons with all of Node's authority.
Most native frameworks (Qt) link plugins as plain shared libs with
zero verification.

Carbon's design - one symbol, one v-table, host-mediated capabilities
- is already better. The work is to make every operation explicitly
authority-checked.

## Implementation in Carbon

### Loader hardening

`LoadLibraryW` / `dlopen` have known foot-guns:

**Windows**:

- DLL planting: a plugin DLL that depends on `version.dll` will load
  whatever `version.dll` is found first on the search path. Use
  `LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
  LOAD_LIBRARY_SEARCH_SYSTEM32`; never the default search path.
- KnownDLLs poisoning: addressable by checking `\\KnownDlls\\` against
  expected hashes at startup.
- Always-pin SafeDllSearchMode (registry) at the user level on
  install.

**Linux**:

- `LD_PRELOAD`, `LD_LIBRARY_PATH`: set `AT_SECURE` indirectly by
  setuid-ing once during install and exec-ing back; or simply audit
  the plugin's transitive deps and ship them all in the bundle.
  `RPATH` set to `$ORIGIN`-relative; never `RUNPATH` with a
  user-controlled path.
- Clear `LD_AUDIT`, `LD_DEBUG`, `LD_BIND_NOW` from the environment
  before spawning plugin processes.

**macOS**:

- DYLD_INSERT_LIBRARIES blocked by hardened runtime (signed binaries
  with the runtime flag set).
- `dlopen` with `RTLD_NOW | RTLD_LOCAL` so symbols do not leak into
  the host's namespace.
- Notarisation enforced.

### Manifest verification before load

Before `dlopen`/`LoadLibraryW` runs:

1. Read the plugin's signature record (Sigstore or fallback chain).
2. Verify the SHA-256 of the on-disk file matches the manifest.
3. Verify the manifest's anti-rollback counter against the host's
   stored counter (refuse to load older than seen).
4. Verify the manifest's declared ABI version is compatible.
5. Verify the manifest's declared isolation tier matches the host's
   policy.

Only then load. The verification result is recorded in the host log
with a unique nonce so a future audit can prove the load decision.

### Symbol surface

The plugin exports exactly `carbon_plugin_entry`. The host's loader
verifies this is the only exported symbol with public visibility:

- Linux: walk the `.dynsym` table; reject if anything besides the
  entry symbol and the standard libc init/fini is `STB_GLOBAL` and
  `STT_FUNC` with default visibility.
- Windows: walk the export table; reject if more than one named
  export.
- macOS: same via Mach-O export trie.

Any extra exported symbol is a smell - it suggests the plugin is
being used as a generic library, which it should not be.

### Versioning

ABI version 1 is the contract today. Forward compatibility:

- Host advertises max ABI it supports; plugin advertises min/max it
  needs. Common range = the protocol.
- Adding a v-table slot requires bumping `struct_size` and the host
  filling new slots with stubs that return `CarbonError::Unsupported`
  for v1 plugins.
- Removing a v-table slot is a major version bump.

Track the v-table layout in a versioned header file; plugins compile
against the version they need; mismatched versions fail at handshake,
not at use.

### Handle/capability passing only

The v-table never takes raw pointers from JS or untrusted strings
that the host has not normalised:

- Filesystem ops take `CarbonHandleId` of an open fd, not a path.
- Network ops take `CarbonHandleId` of a connected socket, not a URL.
- The plugin asks for `path -> handle` via a brokered host call;
  the host validates the cap token and returns the handle.

This is an extension of the capability discipline in `01`. It moves
the trust boundary from "every plugin function" to "the host's
broker," which is one place to harden.

### In-process vs out-of-process trade-offs

| Property | in-process (tier 0/1) | out-of-process (tier 2+) |
|---|---|---|
| Per-call latency | 50-100 ns | 5-20 us |
| Crash isolation | none (plugin OOPS = host OOPS) | full |
| Memory isolation | none | full |
| Hot reload | possible but tricky | trivial (kill, restart) |
| Pointer passing | possible | forbidden, all by handle |
| State sharing | direct struct access | message passing |

Default is tier 1; high-risk plugins (anything decoding bytes from
untrusted sources) should default to tier 2. Make the policy a
manifest field that the plugin author asserts and the host verifies.

### Hot reload

Hot reload tears down the v-table and reloads the cdylib. Subtle:

- Held handles survive the reload only if the plugin implements the
  `Persist` trait.
- The old cdylib must be `dlclose`d before the new one is `dlopen`ed,
  but Linux ref-counts dlopen; if anything captured a function
  pointer, it can survive. Mitigation: forbid plugin-side closures
  in the host APIs; use handle ids.
- Windows holds the file lock until the DLL is unloaded; copy to a
  temp file at load, delete on unload.

Hot reload should be a development-mode feature only; production
builds disable it because it is a code-execution channel and a
distinct attack surface.

### Failure isolation

If a plugin in tier 0/1 crashes, the host crashes (same address
space). Mitigation: catch SIGSEGV/SIGBUS in a custom handler that
records the offending plugin and rethrows. This does not save the
process but makes post-mortem useful. For tier 2+, the plugin
process exits and the host restarts it (with a backoff to avoid
crashloops as a DoS).

### Anti-revoke checks

A plugin that has been revoked (a stolen-key incident, malicious
publisher) should not load. The host periodically refreshes a
revocation set from the TUF mirror; the loader checks the plugin's
identity against it. See `12-update-mechanism.md`.

## Costs

| Mechanism | Cost |
|---|---|
| Manifest verification | ~5-50 ms per load (signature verify) |
| Symbol surface check | ~1 ms per load |
| Handle/cap broker | ~20 ns per call |
| Hot reload restrictions | development friction only |
| Revocation check | network on refresh; cached otherwise |

## Failure modes

- A plugin that complies with the v1 ABI but contains `unsafe` code
  that scribbles on host state. Mitigation: tier 2 isolation for any
  plugin not first-party.
- A plugin that uses `std::process::Command` (or equivalent) to spawn
  arbitrary subprocesses, bypassing the host's network and FS broker.
  Mitigation: shell.spawn capability, denied by default; in tier 2
  the seccomp filter blocks `execve` outright.
- A plugin that uses `dlopen` itself to load further code. Mitigation:
  in tier 2 the seccomp filter blocks the syscalls; in tier 1 the
  host can audit but cannot prevent.
- The host's broker has a path traversal bug; the cap discipline is
  bypassed via `..`. Mitigation: canonicalise once at grant; never
  re-resolve.

## Prior art

- *Chromium PPAPI* (deprecated) - plugin process model with v-tables.
  Lots of CVE history; the lessons informed mojo.
- *Pulse Audio modules* - in-process plugins with no isolation. The
  cautionary tale.
- *Wasmtime component model* - the modern shape; the host imports a
  WASM component and the component imports nothing it was not given.
  Carbon's tier 4 should match this.
- *Apple Audio Unit Extensions* - out-of-process audio plugins on
  macOS, with a broker. The shape Carbon's tier 2 plugin model
  should match.
- *Microsoft App Extensions / AppContainer* - sandboxed extension
  hosting on Windows. Same idea.
- *VST3* - cross-platform audio plugin ABI; in-process. CVE history
  is non-trivial. A useful study in what goes wrong.
- *Linux dlmopen + namespaces* - load a dso into a separate link map.
  Useful for tier 1 hardening.
- *FreeBSD sandbox(2)* - Capsicum'd plugin hosts.

## Concrete recommendations

1. Verify signature, hash, anti-rollback, and ABI version *before*
   `dlopen`. Refuse to load otherwise.
2. Use `LoadLibraryExW` with safe search flags on Windows; clear
   dangerous env vars on Unix; require hardened runtime on macOS.
3. Restrict the export table to the entry symbol; reject extras at
   load time.
4. Make `isolation` a load-time decision and the default for new
   plugins `process` (tier 2).
5. Disable hot reload in production builds entirely.
