# Capabilities, Permissions, and the v2 ACL Model

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical references:
- https://v2.tauri.app/security/
- https://v2.tauri.app/security/capabilities/
- https://v2.tauri.app/security/permissions/
- https://v2.tauri.app/security/scope/

## Why It Replaced the v1 Allowlist

In v1, `tauri.allowlist` was a flat boolean tree (`fs.readFile: true`, etc.) applied globally to every window. v2 introduces a fine-grained Access Control List (ACL):

- **Permission** — the smallest unit, e.g. `fs:allow-read-text-file`. Defined by plugins and the core.
- **Permission set** — a named bundle of permissions (e.g. `fs:default`, `fs:allow-app-read-recursive`).
- **Scope** — runtime parameters for a permission (paths, URLs, shell commands, etc.).
- **Capability** — a JSON/TOML file binding a list of permissions to a list of windows/webviews and target platforms, optionally referring to specific remote URLs (`remote.urls`).

Resolution at runtime: `(window/webview, command, args) → matching capability → permission → scope check → allow/deny`.

## Capability File

Stored under `src-tauri/capabilities/*.json` (or `.toml`). Discovered automatically; activated via `app.security.capabilities` in `tauri.conf.json`.

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "main-capability",
  "description": "Permissions for the main window",
  "windows": ["main"],
  "webviews": ["main"],
  "platforms": ["macOS", "windows", "linux"],
  "remote": {
    "urls": ["https://*.example.com/*"]
  },
  "local": true,
  "permissions": [
    "core:default",
    "shell:allow-open",
    "dialog:allow-open",
    "dialog:allow-save",
    {
      "identifier": "fs:allow-read-text-file",
      "allow": [{ "path": "$APPDATA/*.json" }]
    },
    {
      "identifier": "fs:scope",
      "allow": [{ "path": "$APPDATA/**" }, { "path": "$RESOURCE/**" }],
      "deny":  [{ "path": "$APPDATA/secrets/**" }]
    },
    {
      "identifier": "http:default",
      "allow": [{ "url": "https://api.example.com/*" }]
    },
    {
      "identifier": "shell:allow-execute",
      "allow": [
        {
          "name": "git",
          "cmd": "git",
          "args": [{ "validator": "^[\\w\\-]+$" }],
          "sidecar": false
        }
      ]
    }
  ]
}
```

Key fields:
- `identifier` — unique within the project.
- `windows` / `webviews` — labels (glob `"*"` allowed). Capability applies only to listed surfaces.
- `platforms` — restrict to OS subset; valid values: `linux`, `macOS`, `windows`, `android`, `iOS`.
- `local` (default `true`) — applies to local content (`tauri://`, `asset://`).
- `remote.urls` — when the webview navigates to one of these URLs, the capability still applies (otherwise remote pages get nothing — secure by default).
- `permissions` — strings (`plugin:identifier`) or scoped objects with `allow` / `deny` arrays.

## Permission Files (Plugin Authoring)

Permissions are declared per plugin under `permissions/*.toml` in YAML/TOML inside the plugin crate. Example (`tauri-plugin-fs/permissions/read.toml`):

```toml
"$schema" = "schemas/schema.json"

[[permission]]
identifier = "allow-read-text-file"
description = "Allows reading UTF-8 text files."
commands.allow = ["read_text_file", "read_text_file_lines"]

[[permission]]
identifier = "deny-read-text-file"
description = "Denies reading text files."
commands.deny = ["read_text_file", "read_text_file_lines"]

[[set]]
identifier = "default"
description = "Default fs permissions: read app-scoped files."
permissions = ["allow-read-text-file", "allow-app-read"]
```

Equivalent YAML form (also accepted):

```yaml
"$schema": schemas/schema.json
permission:
  - identifier: allow-read-text-file
    description: Allows reading UTF-8 text files.
    commands:
      allow:
        - read_text_file
        - read_text_file_lines
set:
  - identifier: default
    description: Default fs permissions.
    permissions:
      - allow-read-text-file
      - allow-app-read
```

The plugin's `build.rs` calls `tauri_plugin::Builder::new(COMMANDS).build()` which compiles these files into the plugin binary and generates JSON schemas consumed by app `capabilities/*.json` (intellisense in editors).

## Scopes

Scopes are typed per permission. Common shapes:

| Plugin | Scope shape |
|---|---|
| `fs` | `{ path: "<glob>" }` — `$APPDATA`, `$RESOURCE`, `$HOME`, `$DOCUMENT`, `$DOWNLOAD`, `$DESKTOP`, `$TEMP` placeholders allowed |
| `http` | `{ url: "<url-pattern>" }` |
| `shell` | `{ name, cmd, args, sidecar }` — args are literals or `{ validator: "<regex>" }` |
| `asset-protocol` (`app.security.assetProtocol.scope`) | array of glob strings |

`deny` always wins over `allow` within the same evaluation.

## Inline vs File Capabilities

Capabilities can be declared inline in `tauri.conf.json` instead of in `capabilities/`:

```json
"app": {
  "security": {
    "capabilities": [
      "default",
      {
        "identifier": "settings-window",
        "windows": ["settings"],
        "permissions": ["dialog:allow-open"]
      }
    ]
  }
}
```

## Runtime Enforcement

Every `invoke` call carries the originating window label. The Rust side runs the ACL check before executing the command handler. A denied call rejects with `tauri::Error::UnknownApi` or `Forbidden` — the JS `invoke` Promise rejects.

Use `tauri build --verbose` to print the full resolved ACL graph during build.

## Generated Schemas

`tauri build` writes `src-tauri/gen/schemas/{desktop,mobile,android,ios,linux,macOS,windows}-schema.json`. Reference these from capability files via `$schema` for editor autocompletion of available permission identifiers.
