# Permissions

## Goals

1. **Single source of truth.** Every permission a Carbon app needs at
   runtime should be visible somewhere in source, not buried in
   `carbon.config.ts` that drifts out of sync.
2. **Compile-time enforcement.** A call that needs `fs:write:./logs`
   should fail to build if the app hasn't declared that permission.
3. **Transitivity.** Pulling in a plugin pulls in the plugin's own
   declared permissions, recursively if it itself uses other plugins.
4. **Auditability.** A reviewer should be able to read
   `dist/.permissions.json` and understand exactly what the app can do
   on the host.

## The `@needs` decorator

```tsx
@needs("fs:read:./assets", "net:https://api.example.com")
export function App() { ... }
```

`@needs` may be attached to:

- a function declaration / expression / arrow,
- a class declaration,
- an `export` declaration (the decorator binds to the exported value),
- the synthetic `default` of a default export (TS supports
  `@needs(...) export default function App() { ... }`).

A *file-level* `@needs` is encoded by attaching the decorator to the
first top-level item in the file. We rejected a `@@needs` (file-level)
form because TypeScript's parser doesn't accept it without a custom
parser plugin.

## Permission grammar

```
perm        ::= category ":" subject (":" arg)?
category    ::= "fs" | "net" | "shell" | "clipboard"
              | "notifications" | "plugin" | <custom-category>
subject     ::= "read" | "write" | "exec" | "*" | <plugin-name> | <url-host>
arg         ::= <path> | <url-pattern> | <plugin-cmd>
```

Examples:

| String | Meaning |
|---|---|
| `fs:read:./assets` | read access to ./assets relative to app root |
| `fs:read:*` | read access to anywhere |
| `fs:write:./cache` | write access to ./cache |
| `net:https://api.example.com` | HTTPS fetch to that origin |
| `net:https://*.example.com` | wildcard subdomain |
| `shell:exec:git` | run the `git` binary |
| `plugin:sysinfo` | load the `sysinfo` plugin |

The category set is closed; custom categories require an explicit
opt-in flag in `carbon.config.ts` (`unsafePermissionCategories: [...]`).

## Collection algorithm

For each module the plugin processes:

1. **Direct.** Every string arg of every `@needs(...)` decorator goes
   into `BuildContext.permissions` after normalisation (`PermissionSet.add`).
2. **Implied by `native fn` / `native signal` / `on`.** For each
   reference, look up the plugin manifest:
   - Always add `plugin:<name>`.
   - Add every entry from `[permissions.<category>]` that the plugin
     declared, scoped to the plugin: e.g. if `sysinfo` declares
     `fs = ["read:/proc"]`, the app's permission set acquires
     `fs:read:/proc`.
3. **Transitive.** If a plugin declares `[plugin-deps]` listing other
   plugins it loads, recursively walk into those.

The resulting `BuildContext.permissions` is flushed to
`dist/.permissions.json` at the end of the build:

```json
{
  "version": 1,
  "permissions": [
    "fs:read:./assets",
    "fs:read:/proc",
    "net:https://api.example.com",
    "plugin:my-plugin",
    "plugin:sysinfo"
  ],
  "sources": {
    "fs:read:/proc": [
      { "kind": "implied", "via": "plugin:sysinfo" }
    ],
    "fs:read:./assets": [
      { "kind": "direct", "file": "src/App.tsx", "line": 12 }
    ]
  }
}
```

The `sources` field is for the auditor to know which file declared
each permission.

## Normalisation

Two permissions that are *semantically* identical should dedupe. The
`PermissionSet` implementation:

- lowercases category;
- strips trailing `/` on path/url args;
- expands `~` to the user's home **only** at runtime, never at build
  (paths in source must be relative to the project root or absolute
  with a literal `/` prefix);
- sorts alphabetically before serialisation.

## Conflict resolution

Two cases:

1. **Wider permission strictly subsumes a narrower one.** `fs:read:*`
   subsumes `fs:read:./assets`; we keep both for traceability but
   `dist/.permissions.json`'s effective set strips the narrower entry
   when the wider one is also present. The host treats the effective
   set as the gate.
2. **Two permissions reference the same plugin with different
   versions.** The DSL doesn't allow two versions of the same plugin
   in one app — it's a build error. (The host loader could in theory
   support it, but the type-generation pipeline can't disambiguate
   `Commands` between two versions.)

## Host handoff

`dist/.permissions.json` is consumed by the Carbon CLI's bundler step,
which:

1. Reads `carbon.config.ts`'s declared `permissions: string[]`.
2. Compares against the build-time set.
3. If the user's declaration is missing entries, the CLI prompts:

   > Permissions used by code but not declared in carbon.config.ts:
   >   fs:read:/proc (implied by plugin:sysinfo)
   >   net:https://api.example.com (declared in src/App.tsx)
   >
   > Add to carbon.config.ts? [Y/n]

4. On `--ci`, the CLI fails the build instead of prompting.
5. The final `carbon.app` bundle ships with the effective permission
   set baked into its header. The host loader reads this header before
   running any TS code.

## Why not infer permissions purely from manifests?

We considered dropping `@needs` altogether and inferring everything
from plugin manifests + analyse-everything. Three problems:

1. Some permissions don't come from plugins (raw `fs:read` via host
   API, `net` for a hand-rolled fetch).
2. Inference makes "why does my app have this permission?" a
   tree-walk instead of a grep.
3. Reviewers want a single explicit list.

So we keep `@needs` for non-plugin permissions and let plugin-implied
ones flow automatically.

## Diagnostics

| Condition | Message |
|---|---|
| `@needs("fs::read:x")` (double colon) | `permission 'fs::read:x' — expected single ':' between category and subject` |
| `@needs("foo:bar")` with unknown category | `unknown permission category 'foo' — known: fs, net, shell, clipboard, notifications, plugin` |
| `@needs(123)` | `@needs() arguments must be string literals` |
| `@needs(...spread)` | `@needs() does not accept spread arguments — use a literal list` |

The first two are warnings during `carbon dev` (so an in-progress
edit doesn't break the loop) and hard errors during `carbon build`.

## Runtime shim

The lowered code does not check permissions — the host does that at the
IPC boundary. But for tests and devtools we provide
`@carbon/dsl-runtime/permissions`'s `assertPermission(name)`, which the
test runner uses to simulate permission-denied responses.
