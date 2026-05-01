# 01 - Capability Model Taken to the Limit

## What it is

Object capabilities are unforgeable references that name an authority
and convey it. A POSIX file descriptor is a capability: you cannot
fabricate fd=7 to point at a file you do not already have, and you
cannot widen its mode after open. A URL is not a capability: anyone
can construct one. The difference matters because in a capability
system the answer to "is this caller allowed to do X" reduces to "does
this caller possess a token T such that T authorises X" and there is
no ambient authority that lets the caller forge T.

Carbon's permission model already encodes capability tokens at the
plugin SDK boundary (`Capabilities::fs_read`, `using fd =
plugin.openFile(p)`). Taking that to the limit means every authority
in the system - file paths, sockets, IPC channels, GPU buffers,
clipboard reads, even the ability to ask the user a question - is
routed through a typed handle that the host owns and revokes. There
is no global `fs::open` in the JS realm. There is no `socket()` syscall
that a plugin can call directly. Every operation that touches the
outside world goes through an indirection that the host can audit.

## Threat model

The attacker is a malicious or compromised plugin running in the
plugin process, plus untrusted or partially-trusted JS code in the
app realm. The asset is everything else: the user's home directory,
the user's network identity, the user's keychain, other plugins'
data. The assumption being attacked is the implicit "if you can name
it, you can use it" assumption that POSIX, Win32, and most language
runtimes inherit.

A second class of attacker is a confused-deputy: an honest plugin
tricked into calling something on behalf of an attacker. Capability
systems neutralise confused deputy attacks by construction because the
authority is always carried in the call, not derived from the
caller's identity.

## Why it changes the landscape

Electron exposes the entire Node API surface to renderers by default,
and the security model is "don't enable nodeIntegration." Tauri has a
better model - per-window allowlists, scoped capabilities - but plugins
still call native libraries directly with the full authority of the
host process, and the IPC layer routes by command name with scope
strings checked at the boundary. Native frameworks (Qt, GTK, Cocoa)
have no permission model at all; they assume the binary is the trust
boundary.

Carbon already has the architecture to do better. The DSL collects
`@needs` at build time and pins them to a lockfile. The runtime
enforces in Rust. Adding object capabilities means treating the
capability tokens as the only references to authorities, not as
parallel metadata to a name-based API. Every `native fn` returns a
typed handle id; the host stores the actual resource, the JS side has
an opaque integer that it passes back. A captured handle id is
revocable; a captured path string is not.

## Implementation in Carbon

The IPC protocol already uses MessagePack with a tagged value model
and a `CarbonHandleId` newtype for resource handles. Extending that
to a full capability discipline:

- Replace path arguments and URL arguments with handle ids wherever
  the host can pre-resolve them. `fs.read("./foo")` becomes a
  two-step: `let h = fs.openRead(scope_token)` then `fs.readChunk(h)`.
  Path traversal is impossible because the path is never re-resolved
  from a string at use time.
- Make every handle id a `(generation, slot)` pair (32:32 in a u64)
  so freed slots are detectable. Generations bump on release. This
  matches the slotmap pattern; see Bevy's `Entity` and Servo's
  `dom::DomTypeHolder`.
- Make the capability set per-realm, not per-process. The JS realm,
  each plugin, and each worker get their own capability table. This
  is the shape POSIX got wrong: process-level permissions are too
  coarse. Capsicum's per-fd rights are the model.
- Make capabilities attenuable. A plugin that holds `fs.read("**")`
  can derive `fs.read("./assets/**")` and pass that to a sub-component
  without the wider authority. Implement as a wrapper handle with a
  parent pointer and a narrowed predicate; the host evaluates the
  intersection at use time.
- Forbid name-based fallback. The `__invokeTyped()` wrapper that
  `native fn` lowers to should refuse string-keyed dispatch unless
  the receiver explicitly opts in. Tauri's command-by-name model is
  fine for a small surface but rots as the surface grows.

Concretely in Rust:

```rust
pub struct CapHandle<T> {
    id: HandleId,
    _phantom: PhantomData<T>,
}

pub trait Authority: Sized {
    type Op;
    fn check(&self, op: &Self::Op) -> Result<(), CapError>;
}

pub struct FsRead { resolved_root: PathBuf, glob: GlobSet }
impl Authority for FsRead {
    type Op = OpenRead;
    fn check(&self, op: &OpenRead) -> Result<(), CapError> {
        let abs = self.resolved_root.join(&op.relative);
        if !abs.starts_with(&self.resolved_root) { return Err(CapError::Escape); }
        if !self.glob.is_match(&abs) { return Err(CapError::Denied); }
        Ok(())
    }
}
```

The `resolved_root` is canonicalised once at grant time and never
re-derived from caller-supplied input. Symlinks are resolved with
`O_NOFOLLOW` semantics or `RESOLVE_NO_SYMLINKS` (Linux 5.6+) /
`PathFileExists` plus reparse-point checks (Windows). TOCTOU between
check and use disappears because there is no check-and-use; the
handle *is* the open fd.

## Costs

Performance: each authority op now goes through a u64 -> Arc<CapHandle>
lookup. With a slotmap that is a single indexed load and a generation
compare; under one nanosecond when warm. Compared to the IPC frame
cost it is invisible.

Developer complexity: app authors no longer write `fs.read("./foo")`
inline. They write `using r = fs.openRead("./foo")` and use the
handle. That is the price; it is also the TC39 explicit-resource
shape which Carbon already chose. Tooling can sugar the common cases.

Binary size: negligible (a slotmap and some glob matchers). UX
friction: zero, because end users see permission prompts the same way.

Platform availability: full on every OS Carbon targets; no kernel
support required.

## Failure modes

The model collapses if the host accidentally exposes ambient authority
through a side door. Examples to watch:

- `console.log` writing to a file the user did not authorise.
- An error message that leaks an absolute path.
- A debug build that re-enables a name-based dispatch path.
- A plugin that calls `libc::open` directly. The host cannot stop
  this without out-of-process isolation; the capability discipline is
  a contract, not a sandbox. (See `02-sandbox-architecture.md`.)

The model also fails if the developer writes a plugin that hoards
broad capabilities and exposes them through a wide RPC surface to
other plugins. This is the confused-deputy case; mitigations are
attenuation (force narrowing on delegation), audit logs, and per-call
scope inspection in the host.

The third failure mode is capability hoarding by central authority
brokers. If the manifest grants `fs.read("**")` to a "filesystem
helper" plugin and twenty other plugins call it, the model has been
reduced to the brokering plugin's policy, which is invisible to the
user. Mitigation: forbid wildcard root grants; require attenuation at
delegation; surface broker patterns in the audit tool.

## Prior art

- *Capsicum* (FreeBSD, Linux out-of-tree) - per-fd rights, the
  process enters capability mode and loses ambient authority. The
  rights mask on each fd is the canonical example. Got right: the
  rights are unforgeable. Got wrong: not portable, never landed
  upstream on Linux.
- *seL4* - capabilities as kernel objects, formally verified. Got
  right: literally proves the model is sound. Got wrong: requires
  rebuilding the world above the kernel.
- *Fuchsia / Zircon* - object handles as the only kernel ABI; no
  syscalls take strings. The model Carbon should aspire to. Got
  right: kernel-enforced unforgeability. Got wrong: years to build a
  real userland on top.
- *Plan 9* - per-process namespaces; not capability-by-token but
  capability-by-mount. Adjacent and instructive.
- *macaroons* (Birgisson et al., 2014) - cryptographically attenuable
  bearer tokens; used by Hyper and Tarsnap. Carbon's
  delegation/attenuation story should look like a macaroon-lite.
- *Tauri v2 capabilities* - the closest direct prior art; per-window
  scopes, JSON capability files. Carbon goes further by making the
  JS-side reference itself a handle id, not a name.
- *Browser permissions* - origin-scoped, name-based; the model Carbon
  is escaping. Got right: prompts and origin isolation. Got wrong:
  ambient `fetch` over the network identity; no fine grain.
- *iOS app sandbox + entitlements* - the binary's authority is fixed
  at signing time; no in-process attenuation. Carbon should match
  this at the package boundary and exceed it inside.

## Concrete recommendations

1. Add `CapHandle<T>` to the host crate before any further IPC work.
2. Forbid string-keyed dispatch in v1; require typed handles for all
   filesystem, network, and clipboard operations.
3. Implement attenuation as a wrapper handle; surface it as
   `handle.narrow(scope)` in the SDK.
4. Generate the lockfile from the static collection pass with one
   line per granted authority; PR reviewers see authority diffs.
5. Audit every public host API quarterly for ambient-authority leaks.
   Make it a release blocker.
