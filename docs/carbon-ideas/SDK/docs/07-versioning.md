# 07 — Versioning and Compatibility

Three independent version axes, three independent commitments.

## 1. The axes

| Axis                 | Lives in                                      | Bumps when                                 |
|----------------------|-----------------------------------------------|--------------------------------------------|
| **ABI version**      | `plugin.toml::runtime.abi_version` and the host's `CarbonHostV1.abi_version` | Breaking change to the v-table |
| **Wire version**     | The `version` byte in every frame             | Breaking change to IPC framing or kinds    |
| **SDK semver**       | `carbon-plugin` crate / Zig package           | Anything per semver                        |

Loosely: ABI is the contract between *binary* host and plugin; wire is
the contract between *host* and *TS bundle*; SDK semver is the contract
between *the plugin SDK* and *plugin source code*.

## 2. ABI version

Currently `1`. A bump to `2` would happen if:

- A field in `CarbonHostV1` changes type or semantics.
- An existing function pointer's signature changes.
- A reserved-zero field becomes meaningful with a non-default behaviour.

It does **not** happen for *additive* changes — appending a field to
the v-table struct is forward-compatible, gated by `struct_size`.

A host running ABI 2 may still load ABI 1 plugins by populating a
`CarbonHostV1` v-table alongside `CarbonHostV2`. Whether to ship that
shim is a per-engine-release decision; the SDK *requires* it for at
least one minor host version after a major ABI bump (so plugin authors
have a window to migrate).

A plugin running ABI 1 against an ABI 2 host should `init` cleanly. A
plugin running ABI 2 against an ABI 1 host must refuse with
`CarbonInitError::HostTooOld`.

## 3. Wire version

Currently `1`. The wire is the most expensive thing to evolve because
both the TS runtime and the host are involved. The discipline is:

- **Add new optional MessagePack keys** to existing payload shapes —
  no version bump needed; both ends must ignore unknowns.
- **Add new message kinds** — bump `version`. Old clients ignore
  unknown kinds *only* if the host advertises them in `Hello.extras`;
  otherwise the client closes.

A wire 2 will carry forward all wire 1 message kinds, with potentially
new shapes. It is not a full reset.

## 4. SDK semver

The plugin SDK (`carbon-plugin` crate) follows semver:

- **Patch** (0.1.x → 0.1.y) — bug fixes, doc improvements, no source
  break, no ABI implication.
- **Minor** (0.1.x → 0.2.0 *while pre-1.0*) — additive APIs, optional
  new traits, a *deprecation warning* on something old. Source-compat;
  the same plugin source must continue to compile.
- **Major** (0.x → 1.0, 1.x → 2.0) — source-breaking. The same plugin
  source may not compile.

The pre-1.0 line treats minor as a soft major. We will not ship a 1.0
until the ABI itself is shipped to a third party.

The SDK's *runtime* compatibility with the host is *not* governed by
SDK semver; it is governed by the ABI version. A 0.1 SDK may target ABI
1 and continue to work against future hosts as long as ABI 1 is still
supported by the host.

## 5. Compatibility matrix (target state at v1.0)

```
                Host engine
                ┌────────────────────────────┐
                │ 0.4.x  0.5.x  0.6.x  1.0.x │
SDK 0.1 (ABI 1) │   ✓     ✓     ✓     ✓ *  │
SDK 0.2 (ABI 1) │   —     ✓     ✓     ✓ *  │
SDK 0.3 (ABI 2) │   —     —     ✓     ✓     │
                └────────────────────────────┘

* with the ABI 1 compat shim shipped through 1.0.x; dropped in 1.1.x.
```

## 6. The `requires-abi` field

A plugin may declare a *minimum* ABI:

```toml
[runtime]
abi_version       = 1
requires_host_abi = 1     # default; bumps if you pull in features added later
```

A future SDK 0.2 that adds (say) GPU compute may set `requires_host_abi
= 2` automatically. A plugin pinned to SDK 0.1 will continue to set 1.

## 7. Symbol stability

Symbol names exposed by the SDK to plugin authors (e.g.
`carbon_plugin::Context`, `carbon_plugin::command!`) are stable per the
SDK semver above. Symbol names *exported* by the plugin to the host
(only `carbon_plugin_entry`) are stable per the ABI version.

There are no other public symbols on the FFI surface. In particular:

- The plugin must not re-export `_start`, `_init`, `DllMain`, or any
  language runtime hooks.
- The Rust SDK strips symbols other than `carbon_plugin_entry` in
  release (`-Cstrip = symbols`); the Zig SDK uses `-fvisibility=hidden`
  with a single `--export carbon_plugin_entry`.

## 8. Dependency policy

The plugin SDK *itself* uses semver-incompatible-friendly dependencies
where possible. We pin externally-visible types:

- `serde::Serialize` — re-exported under `carbon_plugin::serde::*`.
  This means a plugin using `carbon_plugin::serde` does not break when
  `serde` 2.0 is released; the SDK can pin its internal version.
- `tracing` — re-exported under `carbon_plugin::tracing`.

Plugins that bypass the re-export and depend directly on `serde`/
`tracing`/etc accept the consequences of those crates' own semver.

## 9. What `carbon plugin check` does

`carbon plugin check` (CLI subcommand) verifies, before the host runs:

1. Plugin's declared `requires_host_abi` is ≤ the engine's max.
2. Wire version of the engine matches the SDK's expected wire.
3. Permissions in `plugin.toml` are a subset of those granted in
   `carbon.config.ts`.
4. Every command in `plugin.toml` has a matching `#[command]` in source
   (Rust) or registered name (Zig); every event in `[events]` is
   `emit`ted at least once in source.

Failures are surfaced as a single error with file:line citations.

## 10. Deprecation cycle

When the SDK marks an API deprecated:

1. **One minor release** with `#[deprecated]` and a `note` explaining
   the replacement; old API still works.
2. **Subsequent major release** removes it.

The SDK's CHANGELOG records every deprecation under a `## Deprecated`
section so you can grep one file to know the migration path.
