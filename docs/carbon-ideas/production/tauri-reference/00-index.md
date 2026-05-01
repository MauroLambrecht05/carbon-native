# Tauri 2.x Reference Dossier — Index

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

## Version Coverage

This dossier targets **Tauri 2.x** (stable since late 2024). Where v1 behaviour differs materially, this is noted inline. The reference covers desktop (Windows / macOS / Linux) and mobile (Android / iOS) targets introduced in v2.

Key version anchors assumed:
- `@tauri-apps/cli` 2.x
- `@tauri-apps/api` 2.x
- `tauri` Rust crate 2.x
- `tauri-build` 2.x
- `tauri-bundler` 2.x
- Plugin crates `tauri-plugin-*` 2.x (separate semver per plugin)

## Sourcing Caveat

All content here is reconstructed from training knowledge. The Tauri project iterates on the CLI, ACL model, plugin APIs, and bundler flags between minor versions. **Before relying on any flag, key, or API in production, cross-check against:**

- Main docs: https://v2.tauri.app/
- API reference: https://v2.tauri.app/reference/
- Config schema: https://v2.tauri.app/reference/config/
- CLI: https://v2.tauri.app/reference/cli/
- ACL: https://v2.tauri.app/security/
- Plugins: https://v2.tauri.app/plugin/

## Table of Contents

1. [01-project-and-config.md](./01-project-and-config.md) — Project layout and `tauri.conf.json`
2. [02-cli-reference.md](./02-cli-reference.md) — `tauri` CLI subcommands
3. [03-build-and-bundle.md](./03-build-and-bundle.md) — Build pipeline and installer formats
4. [04-updater.md](./04-updater.md) — Auto-updater plugin and manifest
5. [05-capabilities-v2.md](./05-capabilities-v2.md) — Capabilities, permissions, ACL
6. [06-plugins-and-ipc.md](./06-plugins-and-ipc.md) — Plugins, `invoke`, channels, events
7. [07-signing-and-notarization.md](./07-signing-and-notarization.md) — Code signing per OS
8. [08-pain-points.md](./08-pain-points.md) — Recurring issues and migration concerns

## Conventions

- Paths use forward slashes regardless of host OS.
- JSON snippets are illustrative; comments (`//`) are not valid in `tauri.conf.json` and are used only for annotation in this dossier.
- "v1" refers to Tauri 1.x; "v2" to Tauri 2.x.
