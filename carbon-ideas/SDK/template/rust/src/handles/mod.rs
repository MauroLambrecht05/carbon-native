//! Resource handles surfaced from this plugin to the TS layer.
//!
//! A "handle" is a long-lived object the plugin owns — a file watcher,
//! a database cursor, a worker process, a network subscription. The TS
//! side gets an opaque ID; the bytes never round-trip. See
//! `../../../docs/05-resource-handles.md`.
//!
//! The template ships no handles by default (the plugin only has ping
//! and echo). When you add one:
//!
//! 1. Define the type and impl `Drop` for synchronous teardown.
//! 2. Implement `HandleType` so the SDK knows the wire tag.
//! 3. Bump `[handles]` in plugin.toml if your live count is unusual.
//! 4. Return `Handle<T>` from a command; the TS side wraps it in a
//!    `using`-friendly Disposable.
//!
//! The example app (`examples/system-info-app/plugins/sysinfo`)
//! demonstrates a real `Watcher` handle.

#![allow(clippy::module_inception)]

// Add `mod my_handle;` lines as you grow the plugin.
