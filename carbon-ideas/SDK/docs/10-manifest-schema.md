# 10 — Manifest Schema (`plugin.toml`)

The full schema for a plugin manifest. This is the source of truth; the
CLI's validator follows this document.

## 1. Top-level structure

```toml
[plugin]
[runtime]
[permissions]
[commands]
[commands.<name>]                   # optional per-command overrides
[events]
[events.<name>]
[handles]
[config.schema]
[devtools]
```

Any unknown table or key is rejected with a fatal error (no silent
ignore). This makes typos surface immediately.

## 2. `[plugin]` — identity

| Key            | Type     | Required | Notes                                          |
|----------------|----------|----------|------------------------------------------------|
| `name`         | string   | yes      | Lowercase ASCII; `[a-z][a-z0-9-]*`. Becomes the namespace prefix for commands and events. |
| `version`      | string   | yes      | Semver. The host refuses two plugins with the same `name` but different `version` in the same app. |
| `description`  | string   | no       | One line. ≤ 140 chars.                          |
| `author`       | string   | no       |                                                |
| `license`      | string   | no       | SPDX identifier.                                |
| `homepage`     | string   | no       | URL.                                            |
| `documentation`| string   | no       | URL or path.                                    |

## 3. `[runtime]` — engine ↔ plugin contract

| Key                  | Type     | Default  | Notes |
|----------------------|----------|----------|-------|
| `entry`              | string   | `carbon_plugin_entry` | Symbol name. |
| `abi_version`        | int      | required | Currently `1`. |
| `requires_host_abi`  | int      | `abi_version` | Plugin refuses to load against an older host. |
| `hot_reload`         | bool     | `true` in dev, `false` in build | Watch the .dll for changes. |
| `worker_threads`     | int      | auto     | Plugin's tokio runtime size. |
| `blocking_pool`      | int      | shared   | Override blocking pool size. |
| `command_queue_depth`| int      | `64`     | Per-plugin invoke backlog. |
| `crash_quarantine`   | int      | `3`      | After N panics in 60s, refuse further commands until reload. |

## 4. `[permissions]` — declared capabilities

Two arrays of structured tables:

```toml
[[permissions.required]]
kind = "fs.read"
paths = ["./assets/**"]

[[permissions.required]]
kind = "os.info"

[[permissions.optional]]
kind = "net.http"
urls = ["https://api.example.com/"]
```

The full set of `kind` values and their parameters is in
[`02-permission-model.md`](02-permission-model.md). The CLI verifies
that every declared kind is in the closed set.

## 5. `[commands]` — named handlers

```toml
[commands]
ping  = { description = "Health check",        kind = "sync"  }
fetch = { description = "HTTP GET a resource", kind = "async", timeout_ms = 30000 }
tail  = { description = "Stream lines",        kind = "streaming" }
```

| Key            | Type     | Default  | Notes |
|----------------|----------|----------|-------|
| `description`  | string   | none     | Surfaced in devtools and `carbon plugin info`. |
| `kind`         | enum     | `sync`   | One of `sync`, `async`, `streaming`. |
| `timeout_ms`   | int / null | inherits `runtime` | Per-command override. |
| `idempotent`   | bool     | `false`  | Enables retry-on-network-blip in TS runtime. |

A more verbose form is allowed for long descriptions:

```toml
[commands.fetch]
description = """
HTTP GET a resource. Honours the URL allowlist from
[permissions]. Reply is { status, headers, body_handle }.
"""
kind = "async"
timeout_ms = 30000
idempotent = true
```

The CLI's `carbon plugin check` enforces that every name in
`[commands]` matches a `#[command]` (Rust) or registered name (Zig).

## 6. `[events]` — declared emit channels

```toml
[events]
ready    = { description = "Fired once after init"            }
process  = { description = "Process snapshot at 1Hz", replay = "last" }
log_line = { description = "Per-line log emission",   policy = "drop" }
```

| Key            | Type     | Default  | Notes |
|----------------|----------|----------|-------|
| `description`  | string   | none     |  |
| `replay`       | enum     | `none`   | `none` / `last`. `last` caches one event for new subscribers. |
| `policy`       | enum     | `drop`   | `drop` (oldest) or `block` (slow consumer back-pressures). |
| `buffer`       | int      | `256`    | Per-subscription buffer. |

A plugin may not `emit` a channel not declared here — the SDK refuses
at compile time (Rust derive checks the manifest) or at first emit
(Zig — runtime check).

## 7. `[handles]` — resource accounting

```toml
[handles]
max_live = 256
warn_at  = 192
```

See [`05-resource-handles.md`](05-resource-handles.md). Both keys are
optional with sensible defaults.

You may declare per-type-tag overrides:

```toml
[handles.types.FileWatcher]
max_live = 32
```

## 8. `[config.schema]` — user-editable settings

```toml
[config.schema]
greeting = { type = "string", default = "hello", description = "Word used by echo" }
poll_ms  = { type = "int",    default = 1000, min = 100, max = 60000 }
verbose  = { type = "bool",   default = false }
flavours = { type = "array", items = "string", default = [] }
```

| `type` value | Extra keys                    |
|--------------|-------------------------------|
| `string`     | `default`, `pattern` (regex)  |
| `int`        | `default`, `min`, `max`       |
| `float`      | `default`, `min`, `max`       |
| `bool`       | `default`                     |
| `array`      | `items` (one of the others), `default` |
| `enum`       | `values: [string]`, `default` |

The host validates incoming configs against this; the plugin sees a
*pre-validated* `Config` shape (Rust: `serde::Deserialize`; Zig:
comptime field-walker). Validation failures are reported to the user
in the host's settings UI before the plugin loads.

## 9. `[devtools]` — panel registration

```toml
[devtools]
panel = { id = "sysinfo.processes", title = "Processes", refresh_ms = 1000 }
```

Optional; requires the `devtools.panel` capability. See
[`06-devtools-integration.md`](06-devtools-integration.md).

## 10. Validation order

`carbon plugin check` runs validators in this order; first error stops
the run:

1. TOML parses.
2. Schema check (this document).
3. Cross-reference: every `[commands.*]` key is also in source; every
   `emit("X")` in source is in `[events]`.
4. Permissions: every `kind` is in the closed set; param shapes match.
5. Granted-vs-requested: `carbon.config.ts` grants every `required`
   permission.

The CLI reports all of (3) and (4) at once when possible — the user
gets one round-trip even if there are five missing commands.

## 11. Worked example

Used in `template/rust/plugin.toml` and `examples/system-info-app/plugins/sysinfo/plugin.toml`.
See those files for production-shape manifests.
