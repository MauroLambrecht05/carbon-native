# Versioning policy for the plugin ABI

The plugin ABI is a commitment. A plugin author writes against `CarbonHostV1` today; carbon-native ships v1.0; six months later carbon-native ships v1.1. The plugin author either rebuilds against the new SDK or expects their existing binary to keep working. If we break their binary on minor versions without warning, the trust we built in `signing-and-trust.md` and the polish we built in `hot-reload.md` are wasted — plugin authors will adopt the framework warily, will demand frozen versions, will write defensive shims.

If, on the other hand, we promise more compatibility than we can deliver, the kernel either ossifies (we can't add features without breaking plugins) or ships compat shims forever (each version of the ABI is supported in parallel until forever, and the host's plugin-load code becomes a museum). Neither outcome is what bet 5 (stable plugin ABI past v1) is asking for.

This file specifies the versioning policy: what changes count as breaking, what changes are forward-compatible, what the compat-shim window looks like across minor versions, what the pre-1.0 stance is (we may break minors with clear signalling), and how `carbon plugin check` enforces the rules at install time so an incompatible plugin never reaches the running host.

This is a feature brief, not a CHOICE. The shape comes from `carbon-ideas/SDK/docs/07-versioning.md` and is mostly determined: a single integer `abi_version` plus a `struct_size` field for additive growth, a one-minor compat-shim window after a major bump, `requires_host_abi` in `plugin.toml` declaring a minimum host ABI, and `carbon plugin check` blocking incompatible plugins at install time. The decisions are operational: how strict is the pre-1.0 stance, what counts as "additive" exactly, how the SDK signals deprecations, and what the matrix of (host version, plugin version) compatibility looks like.

## The three version axes

There are three independent versions in the plugin world, lifted from the SDK doc. Conflating them is a frequent source of confusion, so the policy starts by separating them.

| Axis | Lives in | Bumps when |
|---|---|---|
| **ABI version** | `plugin.toml::runtime.abi_version` and the host's `CarbonHostV1.abi_version` field | Breaking change to the v-table layout or semantics |
| **Wire version** | The `version` byte in every IPC frame between host and TS | Breaking change to IPC framing or message kinds |
| **SDK semver** | `carbon-plugin` crate / Zig package version | Anything per semver (source-level changes) |

ABI is the contract between the *binary* host and the *binary* plugin. Wire is the contract between the *host* and the *TS bundle*. SDK semver is the contract between the *plugin SDK source* and the *plugin author's source code*.

This file covers the ABI axis; the wire axis lives in `05-build-pipeline/` and the SDK axis is the SDK package's own concern. They evolve independently. A plugin compiled against SDK 0.3 may target ABI 1; a host running ABI 2 may continue to load ABI 1 plugins via a compat shim; the wire format may bump to wire 2 without changing the plugin ABI at all.

## The `abi_version` integer

The host advertises a single integer in `CarbonHostV1.abi_version`. The plugin advertises the same in its own `CarbonPluginV1.abi_version`. The handshake at load:

- Host's ABI version is the highest one it implements natively.
- Plugin's ABI version is what it was compiled against.
- If `plugin.abi_version > host.abi_version`: plugin is too new for this host. Refuse to load with `CarbonInitError::HostTooOld`.
- If `plugin.abi_version < host.abi_version`: host should support the older ABI via a compat shim. If it does, load proceeds via the shim. If it doesn't, refuse to load with `CarbonInitError::AbiUnsupported`.
- If `plugin.abi_version == host.abi_version`: load proceeds natively.

The integer is an opaque sequence number, not a semver tuple. ABI 1, ABI 2, ABI 3. The first ABI break gives us 2, the second gives us 3. We do not have major.minor for the ABI; the integer captures everything that matters at the binary boundary.

Why a single integer rather than (major, minor): because the additive forward-compat story is handled by a *separate* mechanism — `struct_size` — that lets us add fields to v-tables without bumping the integer at all. So ABI 1 is the v-table shape we ship at v1.0, plus all additive growth thereafter. ABI 2 only happens if we have to *change* something already in ABI 1 — rename a field, alter a function pointer's signature, change the meaning of an existing slot.

In a healthy framework's life, ABI integer bumps should be rare. We expect ABI 1 to last from v1.0 until something genuinely forces a break — likely years. The additive `struct_size` mechanism absorbs almost all evolution.

## Forward compatibility via `struct_size`

Both `CarbonHostV1` and `CarbonPluginV1` lead with `abi_version` and `struct_size`. The size lets either side know how many bytes of the v-table are valid:

```c
typedef struct CarbonHostV1 {
    uint32_t abi_version;
    uint32_t struct_size;
    // ... fields ...
} CarbonHostV1;
```

Forward compat works like this:

- Host v1.0 ships `CarbonHostV1` with size 256 bytes (say). Plugin compiled against the v1.0 SDK assumes the struct is 256 bytes and reads up to that.
- Host v1.1 adds a new field at the end, growing the struct to 264 bytes. The host now sets `struct_size = 264`. The plugin compiled against v1.0 SDK sees `struct_size = 264 > 256` and continues to read only the first 256 bytes — it doesn't know about the new field, doesn't read it, doesn't crash.
- A new plugin compiled against the v1.1 SDK assumes the struct is 264 bytes. The host sets `struct_size = 264`; the plugin reads up to the new field and uses it. Both sides happy.
- If a plugin compiled against v1.1 SDK runs on a v1.0 host, the host sets `struct_size = 256` and the plugin sees `struct_size < 264`. It must check before reading the new field and gracefully degrade — typically by refusing to use the feature that needed it. The SDK provides a helper macro for this check; plugin authors don't have to write the check by hand.

The rules:

- **Fields are append-only.** New fields go at the end of the struct. We never insert in the middle, never remove, never reorder.
- **Existing fields keep their semantics.** A function pointer's signature is frozen. If we want a new behaviour, we add a new function pointer next to the old one, with the old one staying valid.
- **Reserved-zero fields can become meaningful** only if their default value (zero, null, etc.) is the "the host doesn't support this" signal. A non-zero default would change behaviour for old plugins that never set the field, which is a break.
- **The size only grows.** A future minor that shrinks the struct would break old plugins; we don't do that.

Same rules apply to the plugin-side `CarbonPluginV1`. The plugin can fill in or omit trailing fields the host doesn't know about, and the host reads only what it knows.

This is the standard struct-size-gated compat pattern from COM, LV2, VST3, Apache modules, the wasmtime component model, and any number of long-lived C ABIs. It's well-trodden ground; the Carbon-specific bit is freezing the rule set in writing so plugin authors and SDK maintainers know the same thing.

## What counts as additive and what counts as breaking

Additive (no ABI bump needed; `struct_size` grows):

- Adding a new field at the end of the host or plugin v-table.
- Adding a new lifecycle hook to `CarbonPluginV1` (e.g. `on_low_memory`).
- Adding a new function pointer to `CarbonHostV1` (e.g. `metric_summary`).
- Adding a new error code to a return-code enum, *if* the enum is documented as "old code may receive new error codes; treat unknown as a generic error."
- Adding a new manifest field in `plugin.toml` that the host treats as optional.
- Adding a new closed-set kind to the permission system (`permission-model.md`'s closed-kind set is itself append-only).

Breaking (ABI bump required):

- Changing the type or semantics of an existing field.
- Removing or renaming an existing field or function pointer.
- Changing an existing function pointer's signature (parameter count, types, return type).
- Removing an error code (old plugins might still emit it).
- Changing the meaning of an existing field (e.g. a struct field that was "max value" becoming "min value").
- Changing the layout of any struct passed by value through the v-table (because old plugins compiled against the old layout will misinterpret the new layout's bytes).

Soft cases that need explicit policy:

- **Adding a required-but-defaulted parameter to a function pointer.** Hypothetically: `runtime_spawn(task, priority)` where old plugins didn't pass `priority`. The fix: don't change the existing function; add `runtime_spawn_with_priority` as a new field, and have old plugins continue calling the old function which the host implements as "no priority specified, default to normal."
- **Changing a string format that the plugin parses.** The host and plugin agree on string formats (manifest fields, capability serialisations). Changing those formats is a breaking change even though no struct layout moved. The fix: version the format itself (the manifest has `[plugin] format_version = 1`), or freeze it.

The policy is: when in doubt, treat it as breaking. The cost of being conservative is that the SDK occasionally ships two near-duplicate functions to avoid an ABI bump; the cost of being loose is that we silently break plugins that were relying on the old behaviour.

## The `requires_host_abi` field

A plugin may declare a *minimum* host ABI it expects in its manifest:

```toml
[runtime]
abi_version       = 1
requires_host_abi = 1     # default; bumps if the plugin uses features added later
```

The semantics: a plugin built against the v1.0 SDK sets `requires_host_abi = 1` (this is the same integer as the ABI version, indicating "I work on any host implementing ABI 1 or compat-shim for ABI 1"). A future SDK 0.3 that adds GPU-compute helpers sets `requires_host_abi = 1.7` — meaning "I need a host that's at least v1.7 of carbon-native, which is the version that added the GPU-compute v-table fields." The host at load checks: if the host's version is less than `requires_host_abi`, refuse to load with `CarbonInitError::HostTooOld`.

The `requires_host_abi` field uses *minor* granularity — `1.0`, `1.1`, `1.7` — not just the integer ABI version. This is because additive growth happens at minor releases without bumping the ABI integer. A plugin that uses a v-table field added in v1.7 still has `abi_version = 1`, but it needs the host to be at least v1.7 for that field to actually be present. Without minor granularity, the plugin would compile and link against v1.7 but silently misbehave on a v1.5 host (which has the same ABI integer 1 but doesn't have the new field).

The format of `requires_host_abi` is a string `"<major>.<minor>"` to match how the carbon-native version is reported. Patch versions don't affect compat (patches don't add v-table fields by definition).

The Rust SDK's macro emits `requires_host_abi` automatically based on which v-table fields the plugin uses. A plugin that calls `host->metric_summary` (added in v1.7) gets `requires_host_abi = "1.7"` in its manifest. A plugin that uses only v1.0 fields gets `requires_host_abi = "1.0"`. The plugin author doesn't write this by hand; the SDK derives it.

## The compat-shim window

When a major ABI break happens — ABI 1 → ABI 2, which we hope is years away — the host has to support both ABIs in parallel for at least one minor release. The shim window:

- Major ABI break ships in (e.g.) carbon-native v2.0.0. The new host implements both ABI 1 (via a compat shim) and ABI 2 (natively).
- The compat shim translates: when an ABI 1 plugin loads, the host wraps the v2 host functions in a v1-shaped v-table, populating new-since-v1 slots with stubs that return `CarbonError::Unsupported`.
- The shim ships through v2.0.x and at least one minor (v2.1.x) — giving plugin authors time to migrate.
- In v2.2.x (or later, if the ecosystem is still mid-migration), the shim is removed. Plugins still on ABI 1 stop working; the user sees a clear "this plugin requires an older carbon-native; upgrade the plugin" error.

The "at least one minor" rule is the SDK doc's commitment. We can extend the shim window if the ecosystem demands it, but we don't shorten it — once we've promised a window, we deliver it.

For the inverse direction — a plugin built against ABI 2 running on a v1.x host that doesn't know about ABI 2 — the answer is "the plugin refuses to load with `HostTooOld`." The host can't speculatively serve a future ABI it doesn't implement.

The compatibility matrix at the v1.0 boundary, lifted from the SDK doc:

```
                Host engine
                ┌────────────────────────────┐
                │ 0.4.x  0.5.x  0.6.x  1.0.x │
SDK 0.1 (ABI 1) │   ✓     ✓     ✓     ✓ *  │
SDK 0.2 (ABI 1) │   —     ✓     ✓     ✓ *  │
SDK 0.3 (ABI 2) │   —     —     ✓     ✓     │

* with the ABI 1 compat shim shipped through 1.0.x; dropped in 1.1.x.
```

The hypothetical ABI 2 here is a placeholder for what would happen if we ever needed a major break. We expect to ship v1.0 with ABI 1 and stay on ABI 1 indefinitely.

## The pre-1.0 stance

The carbon-native pre-1.0 line (v0.x.y) is allowed to break the ABI between minors with clear signalling. Specifically:

- **A v0.x → v0.(x+1) release may bump the ABI integer.** Plugins built against v0.x are unlikely to load on v0.(x+1) without recompilation.
- **Each minor release announces ABI changes prominently** in the release notes, the CLI's `carbon plugin check` output, and the project README. There's no surprise — plugin authors know what they're getting into.
- **The compat-shim window does not apply.** Pre-1.0, we don't promise to ship ABI 0.5 alongside ABI 0.6. The plugin author rebuilds against the new SDK.
- **The `requires_host_abi` field uses the same major.minor format pre-1.0**, so a plugin built against v0.5 SDK declares `requires_host_abi = "0.5"`.

The reasoning: pre-1.0 is the iteration phase. The ABI shape will absolutely change as we discover what's wrong with the v0.x design. Pretending to commit to stability before we've actually shipped to external authors is dishonest. The honest stance is "we'll iterate freely until v1.0; then we lock down."

This means plugin authors who start before v1.0 sign up for some churn. We document this clearly. The lighthouse plugins (the four reference plugins, plus a handful of early adopters) tolerate it because they're co-evolving with the framework.

The transition: at the v1.0 release, the ABI is frozen. Whatever ABI integer we ship at v1.0 is the long-term commitment. From that point, the additive `struct_size` discipline takes over and we expect ABI integer 1 to last for the framework's lifetime.

## What `carbon plugin check` does at install time

The CLI's `carbon plugin check` subcommand runs all the version-compatibility checks before a plugin is installed (and, in CI, before a build is considered valid). The checks, lifted from the SDK doc:

1. **Plugin's `requires_host_abi` is ≤ host's max.** A plugin that needs v1.7 host features can't be installed on a v1.5 host.
2. **Plugin's `abi_version` is supported by the host.** If the plugin declares `abi_version = 2` and the host only implements ABI 1, refuse.
3. **Wire version of the host matches the SDK's expected wire** (this is the wire axis, but `check` is the place all the cross-axis checks happen).
4. **Permissions in `plugin.toml` are a subset of those granted in `carbon.toml`.** A plugin requesting `fs.read = ["/etc/passwd"]` that wasn't granted that scope refuses install — this is a permission-model concern (`permission-model.md`) but the install-time gate lives in `check`.
5. **Every command in `plugin.toml` has a matching `#[command]` in source** (Rust) or registered name (Zig). Catches drift between manifest and source.
6. **Every event in `[events]` is `emit`ted at least once in source.** Catches manifest declarations that don't correspond to actual emissions — a quality-of-life check for plugin authors.

Failures are reported as a single error with file:line citations. The CLI exits non-zero; CI catches the failure; the install doesn't proceed.

`carbon plugin check` runs as part of `carbon plugin add` automatically; running it manually is for developer iteration ("did my changes break the manifest?"). It's the load-bearing tool that prevents incompatible plugins from reaching production.

## What this looks like to plugin authors

A plugin author's view of versioning:

1. They run `carbon plugin create --use-rust foo`. The scaffold sets `abi_version = 1` and `requires_host_abi = "1.0"` in `plugin.toml`. They write their plugin.
2. They run `carbon plugin publish`. The CLI runs `check`; the manifest declares ABI 1; the publish proceeds.
3. Some time later, the SDK releases v0.3 which adds GPU-compute helpers (a new field in v1.7's host v-table). Our author updates SDK, uses the new helpers, runs `carbon plugin check`. The CLI notices the new helper usage and updates `requires_host_abi = "1.7"` automatically. Republish.
4. A user with carbon-native v1.5 tries to install the new version. `carbon plugin add` fetches the manifest, sees `requires_host_abi = "1.7"`, refuses with "this plugin requires carbon-native v1.7 or later; you have v1.5. Upgrade carbon-native or pin the older version of this plugin."
5. The user upgrades carbon-native to v1.7. Install succeeds.

In this flow, the plugin author wrote zero version-compatibility code. The SDK derived the requirements from usage; the CLI enforced them at install; the user got a clear error explaining the problem. That's the bar.

For SDK upgrades at the source level (SDK semver, not ABI version), the pattern is:

- SDK 0.1 → 0.2: source-compat (additive APIs, deprecation warnings on old APIs). Plugin author bumps their `Cargo.toml` and rebuilds; usually no source change needed.
- SDK 0.2 → 0.3: source-compat in the same way; new API surface that uses ABI features added in some host version that the SDK declares.
- SDK 0.x → 1.0: this is the big bang. Source-breaking changes if any. Plugin author migrates source.

The SDK's `CHANGELOG.md` records every deprecation under a `## Deprecated` section so plugin authors can grep one file to know the migration path. The deprecation cycle is:

1. **One minor release** with `#[deprecated]` and a `note` explaining the replacement; old API still works.
2. **Subsequent major release** removes it.

This matches Rust's standard deprecation cadence and what most ecosystem libraries follow.

## What we don't promise

A few things sound like they'd be part of versioning policy but aren't:

- **We don't promise that an SDK can target multiple ABIs simultaneously.** A plugin author who wants to ship "the same plugin compatible with both ABI 1 and ABI 2 hosts" would have to ship two binaries. The SDK targets one ABI at a time.
- **We don't promise that a plugin built with one Rust toolchain version works on another.** The Rust SDK pins an MSRV (minimum supported Rust version) and updates it explicitly. A plugin built with Rust 1.78 may not work with carbon-native built with Rust 1.85 if some `core` ABI detail changed — though in practice, Rust's `extern "C"` discipline avoids this.
- **We don't promise patch-level compat across SDK versions in arbitrary directions.** SDK 0.1.4 and SDK 0.1.7 are forward-compat (the source the 0.1.4 author wrote compiles against 0.1.7). Backward — running source written against 0.1.7 on the 0.1.4 SDK — is not promised; new APIs were added in 0.1.5 onward and won't exist in 0.1.4.
- **We don't ship a "plugin compatibility shim" for the wire axis.** If the IPC wire bumps from version 1 to version 2, both sides have to be on matching wires. The wire is host-internal; plugin authors don't see it directly.

## Cost model

The versioning policy itself is cheap to implement. The struct-size gate is two `if` statements. The `requires_host_abi` check is a string comparison. `carbon plugin check` is a few hundred lines of validation code.

The expensive part is *discipline*. Every change to `CarbonHostV1` has to be reviewed against "is this additive or breaking?" Every PR that touches the v-table layout needs a CHANGELOG note and a `struct_size` adjustment. Every minor release has to update the compatibility matrix in the docs. The cost is paid in human attention, not code.

The SDK's macros and the `check` tool catch most of the mistakes automatically. A plugin author's `carbon plugin publish` runs the check; a regression in the SDK's emitted v-table (a missing field, a swapped field) shows up as a failed check before the plugin reaches the registry.

## Open sub-questions

1. **What's the exact pre-1.0 messaging for plugin authors?** The README and the CLI both have to make the "ABI may break between minors" stance unmissable. Probably a banner in `carbon plugin create` output for v0.x SDKs. Decide language.
2. **How do we communicate ABI changes in release notes?** A standard section ("ABI changes in this release: added field X to CarbonHostV1; struct_size now 264 bytes; no breaks") in every release. Worth templating now.
3. **What happens when a plugin's `requires_host_abi` is satisfied but a feature it uses got removed in a later host version?** This shouldn't happen under our additive policy, but if we ever needed to deprecate a feature — say, a legacy API that's been superseded — what's the path? Probably "add `deprecated_in = "1.5", removed_in = "2.0"` annotation; emit warnings in `check`; remove in the major bump."
4. **Do we ship a `carbon plugin compat-matrix` command** that prints the full compatibility map for all installed plugins against the current host? Useful for debugging "why doesn't this plugin load." Probably yes; about a day's work.
5. **What's the canonical reference for the v-table layout?** Probably the C header `carbon_plugin.h` in the SDK package, with the SDK's macros generating against it. Worth treating the header as the *primary* source of truth — Rust, Zig, C/C++ all read from the same file.
