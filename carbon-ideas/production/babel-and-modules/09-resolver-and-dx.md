# 09 — Unified Resolver, DX, and Reference Architectures

## Problem

A Carbon user runs `carbon plugin add foo`. What happens? `foo` could be an npm package, a carbon-registry entry, a git URL, a local path, or a built-in. The resolver has to make this consistent without surprising authors who came from a specific ecosystem.

## 9. The unified resolver

### `carbon plugin add <spec>` resolution order

```
spec ::= <builtin>             # "carbon-plugin-fs"  (carbon-shipped)
       | <registry>:<name>     # "registry:fancy-thumbnails"
       | <npm-spec>            # "@scope/carbon-plugin-foo@^1.2.0"
       | <git-spec>            # "github:user/repo#ref" or "git+https://..."
       | <local-spec>          # "./local/plugin" or "file:../shared-plugin"
       | <name>                # bare name — search order applies
```

For a bare `<name>`:

1. Built-in lookup (instant; no network).
2. carbon-registry lookup (`https://registry.carbon.dev/api/plugin/<name>`) — returns metadata pointing to npm/git/etc.
3. npm lookup (`https://registry.npmjs.org/<name>` or scoped equivalent) — accept if package has a `carbon` field.
4. Else: error with suggestions ("did you mean `@scope/carbon-plugin-foo`?").

### What the resolver records

Regardless of source, after resolution the lockfile entry is uniform:

```toml
[[plugin]]
name = "fancy-thumbnails"
version = "1.4.2"
source = "npm"          # or "registry" or "git" or "local"
spec = "@scope/carbon-plugin-foo@^1.2.0"   # what the user wrote
resolved = "https://registry.npmjs.org/..."
integrity = "sha512-..."
artifact_hash = "blake3-..."
runtime = "wasm"
api_version = "1"
capabilities = [...]
```

The `source` field changes how `carbon plugin update` works:
- `npm`: re-resolve via npm semver.
- `registry`: re-resolve via the registry's freshness rules.
- `git`: re-resolve to latest commit on the recorded ref (or pinned commit).
- `local`: never updated by `update` — only by editing.

### CLI surface

```
carbon plugin add <spec> [--runtime wasm|native|js] [--accept-capabilities] [--dev]
carbon plugin remove <name>
carbon plugin update [<name>...]
carbon plugin list [--tree]
carbon plugin info <name>
carbon plugin audit                    # capability report
```

`add` is interactive by default — capability prompts, runtime confirmation. `--accept-capabilities` is the CI flag.

### Workspace and monorepo behavior

Plugins are resolved per-project (the project's `carbon.config.toml` and `carbon-plugins.lock`). In a monorepo, each project gets its own lockfile but shares an npm `node_modules` via `pnpm` workspaces. The resolver detects this and avoids duplicating WASM precompiles across projects (`.carbon/cache/wasm/<artifact_hash>.cwasm` is content-addressed, shared across projects on the same machine).

### Carbon plugins that depend on other Carbon plugins

A plugin can declare `peerDependencies: { "@carbon/plugin-foo": "^1" }` in its `package.json`, with semantics inherited from npm. The host resolves the dependency once and shares the instance — plugins composing in-process is a feature, not an accident.

## 10. Reference architectures — what to learn from

### Tauri's plugin-shell-api

- **Right:** capability-based; plugins declare `tauri.allowlist` in their manifest; the runtime enforces. Cross-platform native via Rust. The same plugin model works on desktop and mobile.
- **Wrong:** plugin author surface is Rust-only — no JS plugins. Onboarding is steep. Tauri's mobile story made this worse before getting better.
- **For Carbon:** capability mechanism is directly transferable. Don't repeat the Rust-only mistake; offer JS/WASM tiers.

### VS Code's extension host

- **Right:** extensions run in a separate process (`extensionHost`); a misbehaving extension can't crash the editor. Extensions are JS (TypeScript). API surface is enormous and stable across years.
- **Right:** marketplace with verified publishers, ratings, telemetry on which APIs each extension uses.
- **Wrong:** no real sandboxing (extensions have full Node access in the host process); native add-ons compound the issue. "Workspace Trust" is a UX patch, not a sandbox.
- **For Carbon:** the separate-process model is gold for stability; copy the daemon-vs-plugin-host split. The full-Node access is the part to *not* copy — Carbon's WASM/isolate tiers do better.

### Bun's native plugins

- **Right:** plugins authored in Zig or via Bun's plugin API; native speed; published as npm packages. Bun's `bun build` plugin API is small and clear.
- **Wrong:** Bun-specific; not portable. Limited capability gating.
- **For Carbon:** Bun proves Zig is a viable plugin authoring language — Carbon already supports this in the SDK. The npm-as-distribution-channel for native plugins is exactly the model in `05`.

### Rspack's loader system

- **Right:** webpack loader compatibility (huge ecosystem inheritance); native loaders in Rust via `rspack_loader_*` crates; SWC-based transforms by default.
- **Right:** clear distinction between "loader" (per-file transform) and "plugin" (lifecycle hook). Carbon should distinguish similarly.
- **Wrong:** webpack loader API is verbose; per-file Rust loaders are heavy to author. Most users still write loaders in JS.
- **For Carbon:** the loader/plugin split is a useful simplification. Adopt it: `kind: "transform"` (per-file) vs `kind: "command" | "lifecycle"` (build-level).

### Vite's plugin API

- **Right:** Rollup-compatible plugin shape (huge ecosystem inheritance); clear lifecycle hooks (`config`, `configResolved`, `resolveId`, `load`, `transform`, `buildEnd`); native tooling integration.
- **Right:** dev/build mode parity — same plugins run in both.
- **Wrong:** plugins are JS-only and run in the host process. Trust is total. Performance ceiling is Node's.
- **For Carbon:** the lifecycle hook vocabulary is well-designed; borrow it. `resolveId` / `load` / `transform` map directly to Carbon's needs.

### Synthesis for Carbon

| Aspect | Source | Carbon adoption |
|---|---|---|
| Capability declarations | Tauri | Yes — manifest field |
| Daemon-vs-plugin-host split | VS Code | Yes — for v2 isolate model |
| Marketplace + verified publishers | VS Code | Yes — carbon-registry |
| Loader/plugin split | Rspack/webpack | Yes — `kind` field |
| Lifecycle hook vocabulary | Vite/Rollup | Yes — borrow names |
| WASM sandbox | (Carbon-original combination) | Yes — primary tier |
| Native via napi-rs | SWC, Biome, etc. | Yes — speed escalation |
| Multi-source resolver | (own design) | Yes |

## DX details that matter

### Error messages

A failing plugin must point at:
- Which plugin (name + version + resolved source).
- Which capability or API call failed.
- The plugin's source location (if source maps are available — and they should be, even for WASM via DWARF).
- A suggested fix or doc link.

Example:

```
error: plugin "@scope/carbon-plugin-foo@1.4.2" attempted fs.read:/etc/passwd
  ↳ declared capabilities: [fs.read:**/*.tsx, fs.write:.carbon/cache/**]
  ↳ this read is not within the declared scope
  ↳ if intentional, update the plugin's package.json carbon.capabilities
  ↳ if unexpected, report at: https://github.com/scope/carbon-plugin-foo/issues
```

### Discoverability

`carbon plugin search <query>` hits the carbon-registry first, then npm with the `keywords` filter `carbon-plugin`. Output is a ranked list with capability summary and runtime tag.

### Local development

`carbon plugin link ./path/to/plugin` symlinks a local plugin into the project, mirroring `npm link` / `pnpm link`. The lockfile records `source = "local"` and the `spec` is an absolute path. Hot-reload (where supported) is automatic on file changes in the linked path.

### Templates

`carbon plugin new <name> --kind transform --runtime wasm --lang rust` scaffolds a working plugin with the correct `package.json`, `Cargo.toml`, sample visitor, and CI workflow that publishes to npm. Lower the floor for new authors.

## Recommended direction

- Land the resolver + lockfile + manifest in v1.1, *before* admitting third-party plugins. The resolver is the foundation everything else stands on.
- Borrow Vite's hook names. Cargo-cult is fine when the original is good.
- Ship `carbon plugin new` from day one — empty templates kill adoption.

## Open questions

- Should Carbon mirror critical plugins on its own infrastructure to defend against npm outages? Probably yes for `@carbon/*`, no for community.
- How does the resolver handle deprecated plugins? Mirror npm deprecation; show on `add` and on every `dev` start; refuse to add new pins to deprecated packages without `--allow-deprecated`.
- Do we need a `carbon plugin doctor` that diagnoses plugin install issues? Yes, eventually — but only after enough installs have happened to learn the common failure shapes.

## Effort sizing

Resolver + lockfile generator: 2 dev-weeks. Manifest spec + validator: 1 dev-week. CLI surface (`add`/`remove`/`update`/`list`/`info`): 2 dev-weeks. `plugin new` templates (×runtimes×languages): 1 dev-week. `plugin search` against registry + npm: 1 dev-week. Total: ~7 dev-weeks for the DX layer.

---

Files written: `00-overview.md`, `01-babel-where-time-goes.md`, `02-babel-migration-strategy.md`, `03-babel-incrementality.md`, `04-node-plugin-model.md`, `05-native-bridges.md`, `06-fast-babel-plugins.md`, `07-jit-warmed-pool.md`, `08-supply-chain-and-trust.md`, `09-resolver-and-dx.md`.
