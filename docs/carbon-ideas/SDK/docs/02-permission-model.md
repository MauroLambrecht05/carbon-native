# 02 — Permission Model

Plugins run in-process with the host. The OS gives us no isolation. The
permission system is therefore **not** a sandbox — it is a least-authority
contract enforced by the host SDK itself, with a clear audit surface.

That distinction matters: a malicious plugin can violate it (by calling
the OS directly). A *non-malicious* plugin that has a bug, was loaded
into the wrong app, or is being audited cannot. This is the threat
model we optimise for.

## 1. The three places permissions live

| Place                      | Owns                                  | Authoritative? |
|----------------------------|---------------------------------------|----------------|
| `plugin.toml [permissions]`| What the plugin *requests*            | No — declarative |
| `carbon.config.ts`         | What the app author *grants*          | Yes — the gate |
| `Capabilities` (runtime)   | What the plugin can use *right now*   | Derived        |

`Capabilities` is the **intersection** of the request and the grant. A
plugin sees only what was granted; an app cannot grant what was not
requested (so removed capabilities are detectable in CI).

## 2. The capability set

A capability is a typed token. The set is closed (no string-based
`unknown` capability is honoured):

| Capability                | Parameter shape                     | Example                          |
|---------------------------|-------------------------------------|----------------------------------|
| `fs.read`                 | path glob                           | `fs.read: ["./assets/**"]`       |
| `fs.write`                | path glob                           | `fs.write: ["${cache}/**"]`      |
| `net.http`                | URL prefix                          | `net.http: ["https://api.x/"]`   |
| `net.tcp`                 | host:port glob                      | `net.tcp: ["*.x.com:443"]`       |
| `shell.spawn`             | program allowlist                   | `shell.spawn: ["git", "node"]`   |
| `clipboard.read`          | —                                   |                                  |
| `clipboard.write`         | —                                   |                                  |
| `notifications.post`      | —                                   |                                  |
| `os.info`                 | —                                   |                                  |
| `gpu.compute`             | —                                   | (rare; passes a buffer handle)   |
| `rpc.call`                | `<plugin>::<cmd>` glob              | `rpc.call: ["sysinfo::*"]`       |
| `events.emit_global`      | event name glob                     | by default, plugins can only emit under their own namespace |

Path globs are normalised by the host (no `..` escapes, symlinks
resolved); the plugin's `Capabilities::fs_read` token already encodes
the resolved set.

## 3. Declaration (plugin author)

```toml
[permissions]
required = [
  { kind = "fs.read",  paths = ["./assets/**"] },
  { kind = "os.info" },
]
optional = [
  { kind = "net.http", urls = ["https://api.example.com/"] },
]
```

`required` causes load to fail with `CarbonInitError::PermissionDenied`
if missing. `optional` is delivered as `Option<Token>`; the plugin
must degrade gracefully.

## 4. Granting (app author)

```ts
// carbon.config.ts
plugins: [{
  path: "./plugins/sysinfo",
  lang: "rust",
  permissions: {
    "fs.read":  ["./assets/**"],
    "os.info":  true,
    "net.http": ["https://api.example.com/"],
  },
}],
```

The CLI:

1. Compares the grant to the plugin's `[permissions]`.
2. Refuses build if a `required` capability is missing.
3. Warns (not errors) if the grant is *broader* than the request — that
   shouldn't happen, but is a sign of stale config.

## 5. Negotiation (load time)

Pseudocode the host runs:

```rust
let granted = config.permissions_for(plugin);
let requested = plugin.toml.permissions;

let unmet_required = requested.required.difference(&granted);
if !unmet_required.is_empty() {
    return Err(LoadError::PermissionDenied(unmet_required));
}

let caps = Capabilities {
    fs_read:  intersect(requested.fs_read, granted.fs_read),
    /* ... */
};
host_v_table.permissions = caps.as_slice();
plugin.entry(host_v_table, &mut plugin_out)?;
```

The plugin's `entry` may *also* refuse based on what it sees:

```rust
#[entry]
fn init(cx: &mut Context) -> Result<()> {
    let net = cx.capabilities().net_http
        .ok_or(InitError::PermissionDenied("net.http required"))?;
    cx.set_state(State::new(net));
    Ok(())
}
```

## 6. Enforcement (runtime)

Every gated host call requires a token. The token is `Copy`, lifetime
`'static`, and uninstantiable except by the SDK from the granted
capability set:

```rust
pub struct FsRead(pub(crate) ());

pub fn read_file<P: AsRef<Path>>(token: &FsRead, path: P) -> io::Result<Vec<u8>> { ... }
```

There is no `unsafe` ladder out of the type. A plugin without `FsRead`
literally cannot call `read_file` — the function isn't reachable.

The host *also* enforces at the syscall boundary (the SDK's
`fs::read_file` ends up calling `host->fs_read`, which re-checks the
path). Defence in depth: a buggy SDK can't accidentally hand a path
outside the granted glob.

## 7. Degradation paths

A well-behaved plugin will:

- **Hide commands** that need an absent capability (don't register them).
- **Surface a structured event** (`<plugin>::permission_required`) so
  the TS side can prompt the user.
- **Continue starting up** — refusing to load on a missing optional is a
  bug, not a feature.

The Rust SDK provides a helper:

```rust
match cx.capabilities().net_http {
    Some(token) => commands::register_with_net(cx, token)?,
    None => commands::register_offline(cx)?,
}
```

## 8. Why not OS-level sandboxing?

We considered seccomp / AppContainer / sandbox-exec. They were rejected
for the SDK's threat model:

- They are platform-specific and inconsistent.
- They cost a process boundary or a syscall filter that breaks every
  native library a plugin might pull in.
- Carbon already does process supervision; the win would be marginal
  given that plugins are vetted at install time.

A future "untrusted plugin" mode may run plugins out-of-process under
seccomp; that is a separate ABI (subprocess + pipe) and is not part of
v1.

## 9. Auditing

`carbon plugin audit <name>` prints:

- The declared `[permissions]`.
- The granted set in `carbon.config.ts`.
- The intersection (what runs).
- Any *capability calls* found in the plugin's source via static
  analysis (Rust: scan for `carbon_plugin::fs::read_file`; Zig: scan for
  `cx.fs.read`). The static analyser cannot prove the absence of unsafe
  syscalls — it surfaces *expected* permission usage so reviewers can
  spot a mismatch.
