# Plugin Distribution

The plugin SDK exists; the path from `carbon plugin create` to a third party running `carbon plugin add my-plugin` does not. This document specifies that path.

## Goals

1. Reproducible installs (same `carbon-plugins.lock` always produces the same plugin set).
2. Cryptographically verified provenance (no install of unsigned or tampered plugins).
3. ABI version refusal at load time, not in production after a crash.
4. No mandatory dependency on a single registry — git URLs, OCI registries, and a default index all work.

## Resolution sources (in priority order)

A plugin reference in `carbon.config.ts` can take any of:

```ts
plugins: {
  "fs":         "^1.2.0",                          // default registry
  "sysinfo":    { registry: "ghcr.io/acme", semver: "^2" },
  "myplugin":   { git: "https://github.com/acme/p", rev: "v1.0.3" },
  "local-tool": { path: "./plugins/local-tool" },
  "private":    { url: "https://internal/plug/p-1.2.tar.gz", sha256: "..." },
}
```

`carbon plugin add <name>[@<spec>]` writes the new entry to `carbon.config.ts`; nothing else is needed.

## `carbon-plugins.lock`

```toml
# carbon-plugins.lock — generated; do not edit
version = 1

[plugins.fs]
version = "1.2.4"
source  = "registry+https://registry.carbon.dev/"
sha256  = "8b9d3e...64-hex..."
abi     = "1"
signature = "RWQf6LR...base64..."
publisher = "carbon-org"
permissions = ["fs:read", "fs:write:scoped"]

[plugins.sysinfo]
version = "2.0.1"
source  = "oci+ghcr.io/acme/"
sha256  = "..."
abi     = "1"
signature = "..."
publisher = "acme.example"
permissions = ["sysinfo:read:cpu", "sysinfo:read:mem"]
```

The `permissions` field is the *declared maximum*; the runtime grants only what the app's `@needs` actually uses, intersected with this maximum. Any expansion requires a new lock entry — supply-chain attacks via permission creep are caught here.

## Registry HTTP API

Default registry is just an OCI-compatible HTTP API. Anyone can host one. Endpoints:

```
GET  /v1/plugins/{name}                    → metadata (latest, versions[], publisher, key id)
GET  /v1/plugins/{name}/{version}          → version metadata (sha256, abi, permissions)
GET  /v1/plugins/{name}/{version}/manifest → plugin.toml
GET  /v1/plugins/{name}/{version}/source   → tar.gz, redirected to CDN
GET  /v1/plugins/{name}/{version}/binary/{target} → prebuilt dylib if available
GET  /v1/plugins/{name}/{version}/sig      → ed25519 signature (minisign format)
GET  /v1/search?q=...                       → paged result list

PUT  /v1/plugins/{name}/{version}          → upload bundle (auth required, signature in headers)
DELETE /v1/plugins/{name}/{version}        → soft-delete (yank), keeps the bytes for installed users
```

ETags + immutable URLs (`/{version}/...` never changes content). Cache in front via Cloudflare/Fastly is straightforward.

## `carbon plugin <subcommand>` reference

### `carbon plugin add <name>[@<spec>]`

```
carbon plugin add fs@^1.2
carbon plugin add github.com/acme/myplugin --rev v1.0.0
carbon plugin add ./plugins/local-tool --path
```

Steps:
1. Resolve spec → concrete version (semver against `/v1/plugins/{name}` for registry, git ls-remote for git URLs).
2. Fetch metadata; verify ABI compatible with current engine (`abi_supported` ⊇ `abi_required`).
3. Fetch source or prebuilt binary.
4. Verify sha256 + ed25519 signature against the publisher's public key (looked up via `[publishers]` in `carbon.config.ts` or system trust store).
5. Write `carbon-plugins.lock` entry.
6. If source-only, run `cargo build` (or `zig build`); cache the dylib under `.carbon/plugins/<name>-<version>/<target>/`.
7. Update `carbon.config.ts` plugins block.

### `carbon plugin remove <name>`

Reverse: rewrite config + lock, prune cache.

### `carbon plugin sync`

Reads the lock, ensures every entry is fetched + built. Used in CI. Equivalent to `npm ci`. Refuses to mutate the lock; if config and lock disagree, fails with a diagnostic.

### `carbon plugin build`

Builds local plugins (those with `path = ...`) into the cache for this platform. Multi-target via `--target`.

### `carbon plugin publish`

```
carbon plugin publish --registry registry.carbon.dev --token-env CARBON_REGISTRY_TOKEN
```

Steps:
1. Run `cargo build --release` and `zig build -Doptimize=ReleaseSafe` for each declared target.
2. Bundle source + prebuilt binaries + plugin.toml into `<name>-<version>.tar.gz`.
3. Compute sha256, ed25519-sign with the publisher key.
4. PUT to the registry; signature in `X-Carbon-Signature` header.
5. Print install instructions + the immutable URL.

## ABI version refusal

`plugin.toml`:

```toml
[plugin]
name = "sysinfo"
version = "2.0.1"
abi = "1"   # major version of the engine ABI this plugin compiles against

[engine]
min_version = "0.4.0"
```

Engine declares `abi_supported = ["1"]` in its embedded build metadata. Mismatch on load → friendly error:

```
Cannot load plugin 'sysinfo' v2.0.1: requires engine ABI 1, this engine supports [0].
Either upgrade the engine to a build supporting ABI 1, or pin sysinfo to a v1.x release.
```

The check happens before any plugin code runs, so a malformed plugin can't poison the engine on the way in.

## Capability negotiation at load

When the engine loads a plugin, it sends a `Hello` IPC packet:

```rust
struct PluginHello {
    granted_permissions: Vec<Cap>,
    engine_abi: u32,
    engine_version: Version,
    instance_id: u128,
}
```

The plugin replies with the set of commands it actually exposes. Any command that requires a permission outside `granted_permissions` is *not registered*. The plugin sees its capabilities reduced; the engine sees a smaller surface. This makes it impossible for a plugin to expose an unauthorised command at runtime even if its source code tries.

## Mirror & proxy

Larger orgs need offline-friendly plugin caches. Two mechanisms:

- **`carbon plugin mirror sync`** — populates a local on-disk mirror suitable for hosting on a static file server.
- **`CARBON_REGISTRY_PROXY=https://internal.proxy.example/plugins`** — the CLI sends all registry traffic to the proxy; the proxy resolves and caches upstream. Same shape as Cargo's `[source.replace-with]`.

## Discovery

`carbon plugin search <query>` queries the configured registry's `/v1/search`. Output table: name, version, publisher, description, downloads-30d. `--json` for tooling. No global namespace squatting protection in v1 — registry policy decides; document it.

## Yanks

Publishers can yank a version (`carbon plugin yank fs@1.2.3`). Yanked versions are still *resolvable* by exact pin (so existing lockfiles keep working) but *unfindable* via semver (so `^1.2` skips them). Same model as Cargo.

## Trust roots

`carbon.config.ts` declares trusted publishers:

```ts
publishers: {
  "carbon-org": { keyUrl: "https://carbon.dev/.well-known/carbon-publishers.txt" },
  "acme.example": { key: "RWS...inline-public-key..." },
}
```

System trust store fallback: `~/.carbon/publishers/` plus a built-in list of well-known orgs. `carbon plugin trust add <publisher> --key <file>` for adding new ones interactively.
