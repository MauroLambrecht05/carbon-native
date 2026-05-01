# 08 — Inter-Plugin RPC

A Carbon app may load several plugins; sometimes one wants to call
another (a `db` plugin used by an `auth` plugin used by the app). This
document specifies how that's wired and where the sharp edges are.

## 1. Addressing

A command address is `<plugin>::<command>`. The same syntax used by TS
to call a plugin works between plugins:

```rust
let user: User = call.invoke("db::find_user", &args)?.await?;
```

There is no separate inter-plugin transport. The host's IPC router
treats a plugin-originated invoke the same as a TS-originated one,
modulo permission checks (§2) and the deadlock rule (§3).

## 2. Permissions

A plugin may invoke another plugin only if it holds the
`rpc.call` capability for that target:

```toml
# auth/plugin.toml
[permissions]
required = [
  { kind = "rpc.call", targets = ["db::find_user", "db::insert_session"] },
]
```

The grant is in `carbon.config.ts`:

```ts
plugins: [
  { path: "./plugins/db", lang: "rust" },
  { path: "./plugins/auth", lang: "rust",
    permissions: { "rpc.call": ["db::find_user", "db::insert_session"] } },
],
```

The target plugin does **not** need to grant anything reciprocally —
it is a callee, not a caller. But it *can* refuse a particular caller
by inspecting `Call::caller()`:

```rust
#[command]
fn find_user(call: &Call, args: FindArgs) -> Result<User> {
    let caller = call.caller(); // Caller::Plugin("auth") | Caller::App
    if !matches!(caller, Caller::Plugin("auth") | Caller::App) {
        return Err(Error::Forbidden);
    }
    ...
}
```

## 3. Deadlock avoidance

Plugin A calls plugin B which calls plugin A — the trivial deadlock.
Two mitigations:

- **Re-entrancy is allowed**: a plugin's command queue is not held
  exclusively while waiting on an outbound RPC. The runtime drives the
  plugin's queue concurrently via tokio tasks, so a recursive call
  resolves like any other.
- **Cycle detection**: the host stamps every invoke with a 64-bit
  `trace_id` and a chain of plugin names. If a plugin appears twice in
  the chain the host returns `kind: "rpc_cycle", data: { chain: [...] }`
  immediately. This is *strict* — even legal recursion (A→B→A on a
  different command) is refused. The recommended workaround is to split
  into two plugins or to avoid the call.

The chain length is also capped (default 8); exceeding it is the same
error.

## 4. Failure modes

| Wire `kind`        | Meaning                                       |
|--------------------|-----------------------------------------------|
| `not_found`        | No such plugin or no such command in it.      |
| `permission_denied`| Caller has no `rpc.call` for this target.     |
| `rpc_cycle`        | Cycle detected (see §3).                      |
| `rpc_unavailable`  | Target plugin is suspended / quarantined.     |
| ... rest as IPC ...| Whatever the target returned.                 |

## 5. Type safety across plugins

The two plugins are independent crates. They cannot share Rust types
directly; the wire is MessagePack. Convention:

- The *callee* publishes a `<name>-types` Rust crate (or Zig package)
  with `Serialize`/`Deserialize` types for its API.
- Callers depend on `<name>-types`, not on the callee plugin.
- The types crate is governed by its own semver; major bumps
  coordinate via the app's lockfile.

The SDK provides no special tooling for this — it's just a regular
crate. We considered codegen from `plugin.toml`'s command shapes but
rejected it: the wire is MessagePack, types are JSON-shaped, and a
hand-written struct compiles as fast as anything codegen would emit.

## 6. Performance

Inter-plugin RPC pays the same MessagePack encode/decode cost as
TS→plugin. There's *no* zero-copy fast path. If two plugins need
high-bandwidth communication:

- Pass a handle to a host-allocated buffer (`gpu.compute` capability,
  or a generic `Buffer` handle) — both sides see the bytes through the
  host.
- Reconsider whether they should be one plugin.

A microbenchmark in `carbon-plugin-test` puts a no-arg, no-reply RPC
at ~6µs round-trip on a recent x86_64 desktop. That's fine for control
flow, not for hot loops.

## 7. Streaming

A streaming command (`kind = streaming` in
[01-plugin-abi.md](01-plugin-abi.md)) returns a handle whose `events`
yield a typed stream. Inter-plugin code uses the same handle:

```rust
let h: Handle<EventStream<LogLine>> = call.invoke("logs::tail", &Args { lines: 1000 })?.await?;
while let Some(line) = h.next().await {
    /* ... */
}
```

The handle bytes never round-trip; only the IDs do.

## 8. Why we ship inter-plugin RPC at all

We considered shipping v1 *without* it, on the theory that the TS layer
is always available as a hub. Rejected because:

- The hub-and-spoke pattern adds a wire round-trip to every plugin-to-
  plugin call.
- It's awkward for plugins that need to call into a "library" plugin
  (a database client used by three other plugins).
- The cost of supporting it is small — it's the same router with
  additional checks.

The cost we *don't* want is mandatory inter-plugin coupling. The
permission gate makes RPC opt-in for *both* parties: a callee learns of
a caller only when invoked; a caller can't reach a target it didn't
declare.
