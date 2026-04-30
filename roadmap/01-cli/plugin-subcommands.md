# `carbon plugin <subcommand>`

The plugin subverb family is the developer's interface to the plugin system. From the CLI epic's point of view, `carbon plugin` is just a set of orchestration verbs — the actual semantics of what a plugin is, how it's distributed, what its ABI looks like, all live in `03-plugin-system/`. This file describes the *commands* and what they do at the orchestration level.

## The full subcommand set

For v1.0:

- `carbon plugin create <name>` — scaffold a new plugin from a template (Rust by default, Zig optional).
- `carbon plugin add <spec>` — install a plugin from a path, URL+sha, or git URL into the current project.
- `carbon plugin remove <name>` — uninstall a plugin from the current project.
- `carbon plugin sync` — bring the local plugin cache into sync with the lockfile (the CI parity command).
- `carbon plugin build` — build all plugins declared in the current project (without doing the rest of `carbon build`'s work).
- `carbon plugin list` — list installed plugins with versions, ABI, source.
- `carbon plugin info <name>` — show detailed info about a single plugin (capabilities required, exposed commands, exposed events, dependencies).
- `carbon plugin check` — validate that the project's plugins are consistent: signatures verify, lockfile matches, capabilities are granted, ABI versions are compatible. (Effectively `doctor` scoped to plugins.)

For v1.1:

- `carbon plugin publish` — push a built plugin to a configured destination. Uses the same flow as `carbon publish plugin` (different command surface, same underlying machinery — see `signer-and-publish.md`).
- `carbon plugin update [<name>]` — bump a plugin to its latest compatible version. Without `<name>`, updates all.
- `carbon plugin search <query>` — search the registry index. Only meaningful once the registry exists in v1.5.

## What `create` does

`carbon plugin create my-plugin` produces a working plugin scaffold in `./my-plugin/`. The scaffold is a real, buildable plugin that:

1. Implements the `carbon_plugin_entry` symbol (per `03-plugin-system/abi-design.md`).
2. Declares one example command and one example event in `plugin.toml`.
3. Includes a `tests/` directory with at least one test that exercises the example command via the `carbon-plugin-test` mock host.
4. Has working `cargo build` (or `zig build` for the Zig template) out of the box.
5. Has a working `cargo test` (or `zig build test`) with the mock host.
6. Has a README.md with the next steps.

The default template language is Rust. `--language zig` switches to Zig. v1.1 might add `--language cpp`; v1.0 ships only Rust scaffolding. (See `03-plugin-system/language-tiers.md` for the deeper question of which languages have an SDK.)

The scaffold is non-interactive by default but takes flags: `--name`, `--description`, `--author`, `--capabilities` (comma-separated). For interactive use, `carbon plugin create` without args prompts.

## What `add` does

`carbon plugin add <spec>` resolves and installs a plugin. The spec can be:

- A local path: `carbon plugin add ./plugins/my-plugin` — useful in monorepos.
- A URL with sha256: `carbon plugin add https://example.com/clipboard-1.2.tar.gz#sha256=abc...` — direct install with integrity check.
- A git URL: `carbon plugin add git+https://github.com/user/carbon-clipboard@v1.2.0` — fetch from git, build from source.
- A registry name@version: `carbon plugin add carbon-clipboard@^1.2` — only works once the registry index exists in v1.5.

The flow:

1. Resolve the spec to a concrete artifact.
2. Verify the signature (ed25519, against publisher's key from `carbon.toml [publishers]` or system trust store).
3. Verify the sha256.
4. Verify the ABI version is compatible with the project's carbon-mini version.
5. Extract into `./.carbon/plugins/<name>/`.
6. Update `carbon-plugins.lock` with the resolved url+sha256+abi+signature_pubkey+capabilities.
7. Update `carbon.toml [plugins]` to declare the plugin (if not already declared).
8. Print confirmation with what was installed.

If any check fails, nothing is installed. The error points at what failed and what to do.

The "registry name@version" path is a v1.5 feature; v1.0 ships path / URL+sha / git only.

## What `remove` does

`carbon plugin remove <name>` deletes the plugin from `./.carbon/plugins/`, removes its entry from `carbon.toml`, and updates the lockfile. If the project's source still has `@needs` annotations referencing the plugin's commands, prints a warning ("X uses commands from this plugin; remove those references too"). Does not modify source code automatically.

## What `sync` does

`carbon plugin sync` is the CI parity command. It reads the lockfile, ensures every plugin listed there is installed at the correct version + sha256, and re-installs any that are missing or wrong. Idempotent. Does not consult the registry; works purely from the lockfile.

This is the verb that runs in CI:

```yaml
- run: carbon plugin sync
- run: carbon build
```

If the lockfile is empty (fresh checkout), `sync` is a no-op. If `add` was run locally and the lockfile got committed but the plugin tarball isn't cached, `sync` re-fetches.

`sync --check` runs in dry-run mode: prints what would change, exits non-zero if anything would. Useful as a CI assertion.

## What `build` does

`carbon plugin build` is for the local-development case where plugins live alongside the app in the same repo (typical for monorepos that own both). It rebuilds every plugin declared as `path = "..."` in `carbon.toml`, using the plugin's own build system (`cargo build --release` for Rust plugins, `zig build` for Zig).

For plugins installed via `add` (already-built artifacts), this is a no-op.

`carbon plugin build --watch` is the dev-time variant: rebuilds plugins on source change, signals the running `carbon dev` to hot-reload them. Depends on `03-plugin-system/hot-reload.md` shipping.

## What `list` and `info` do

`carbon plugin list` prints a table:

```
NAME              VERSION   ABI   SOURCE                              CAPABILITIES
carbon-clipboard  1.2.0     1     registry+carbon-clipboard@^1.2      clipboard.read, clipboard.write
carbon-image      0.4.1     1     path+./plugins/carbon-image          fs.read
my-custom         0.1.0     1     git+https://github.com/.../#abc123   net.http
```

`carbon plugin info <name>` is the detailed view: full manifest contents, all exposed commands with signatures, all exposed events with payload shapes, all required and optional capabilities with descriptions, host ABI requirement, source location, install date, signature verification status.

This is the verb a developer runs when they're trying to remember "what does this plugin do?" without leaving the terminal.

## What `check` does

`carbon plugin check` is the validation pass:

1. For every plugin in the lockfile, verify the locally-cached artifact's sha256 matches.
2. Verify each plugin's signature against the recorded publisher pubkey.
3. Verify ABI compatibility (plugin's `requires_host_abi` is satisfied by the kernel's `abi_supported` range).
4. Verify the project's source `@needs` annotations are fully satisfied by the granted capabilities (cross-references `04-security-and-capabilities/permission-lockfile.md`).
5. Verify that no installed plugin has been removed from `carbon.toml` declarations (orphan check).

Outputs a structured report. Exits non-zero on any failure. Same shape as `carbon doctor` but scoped to plugins.

In CI, this typically runs after `sync` and before `build`:

```yaml
- run: carbon plugin sync
- run: carbon plugin check
- run: carbon build
```

## Authentication and registry credentials (v1.5+)

When the registry index lands in v1.5, `add` and `publish` against the default registry might need credentials (rate-limit avoidance, private registries, etc). The shape:

- `~/.carbon/credentials` (TOML) holds registry credentials per registry URL. Stored encrypted via OS keychain when possible.
- `carbon plugin login <registry-url>` prompts for credentials and stores them.
- `carbon plugin logout <registry-url>` removes them.

These are deliberately *not* `carbon login` (top-level) — there is no carbon account, only registry-scoped credentials. See `command-surface.md` for the rationale.

This is v1.5 territory; v1.0 ships URL+sha install only and doesn't have a credential story.

## Inheriting capabilities through plugin dependencies

When plugin A depends on plugin B, A's capabilities transitively include B's. The lockfile records the union. The CLI reports it clearly:

```
NAME              CAPABILITIES (declared)        CAPABILITIES (transitive)
carbon-http       net.http                       net.http, net.tcp (via carbon-net-core)
```

This matters for security review — the reviewer sees both the direct and transitive surface. Cross-references `04-security-and-capabilities/`.

## What's not in the v1.0 plugin verbs

- **`carbon plugin login` and `logout`** — v1.5+ when registry exists.
- **`carbon plugin yank`** — v1.5+ when registry exists.
- **`carbon plugin trust <pubkey>`** — manage the local trust store. Defer; v1.0 trust comes from `carbon.toml [publishers]`.
- **`carbon plugin diff <a> <b>`** — show what changed between two versions. Nice-to-have, defer.
- **`carbon plugin lint`** — static analysis on plugin source. Useful but is really part of the plugin's own toolchain, not the framework's. Defer.
- **`carbon plugin docs`** — generate plugin docs. The plugin's own docgen tool handles this; we don't ship a separate one.

## Open sub-questions

1. **Does `add` modify `carbon.toml` automatically, or only the lockfile?** I'd lean toward "yes, modify both" — it matches `cargo add`. But for users who want to declare in `carbon.toml` first and then `sync`, the auto-modify is annoying. A `--no-update-config` flag splits the difference.
2. **Is `path = "..."` really a plugin install, or is it just a project-internal dep?** From the lockfile's perspective, `path = "..."` plugins don't get a sha256 or signature (they're built from local source). They still get an entry but the verification is "the path exists and the cargo build succeeds." Worth being clear in the spec.
3. **What happens if two plugins both declare the same command name?** Right now the answer is "last one wins, no warning." It should be: error at `add` time pointing at the conflict, with `--allow-conflict-rename` to auto-rename.
4. **Does `carbon plugin create` add the new plugin to the parent project's `carbon.toml`?** If yes, super convenient (you scaffold and immediately `carbon dev`). If no, more explicit. Probably yes by default with `--no-link` to opt out.

These are decided when the plugin-system epic settles its end of the design (`03-plugin-system/`).
