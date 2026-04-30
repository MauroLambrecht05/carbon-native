//! `my-plugin` — entry point.
//!
//! ## How this plugin is wired up
//!
//! 1. The [`Plugin`] struct in [`mod@plugin`] is annotated with
//!    `#[nova::plugin]`. The macro:
//!      * registers the type as a plugin under the name returned by
//!        `env!("CARGO_PKG_NAME")` — i.e. the folder name,
//!      * implements `nova::Plugin` for the type,
//!      * inserts the plugin into the engine's [`inventory`]-style global
//!        registry so the host binary picks it up at link time.
//!
//! 2. Each submodule of [`mod@extensions`] contains exactly one
//!    `impl <ExtensionPoint> for Plugin` block annotated with
//!    `#[nova::extension]`. The attribute submits that impl to the same
//!    registry, scoped to this plugin's id.
//!
//! 3. The engine's startup pulls every `Plugin` from the registry, collects
//!    each plugin's extension impls, and wires them into the runtime —
//!    commands into the IPC dispatcher, widgets into the renderer, themes
//!    into the theme registry, etc.
//!
//! Because every connection between this crate and the engine goes through
//! the registry, **adding a new extension point** to the engine never
//! requires modifying this file. Drop a new `impl` into a new
//! `src/extensions/<name>/mod.rs` and the engine picks it up.

#![forbid(unsafe_code)]
#![warn(missing_docs, clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

mod plugin;

mod extensions;
mod platform;

// Re-exports. Hosts that want to talk to this plugin from Rust (rare —
// they normally go through TS) can name these.
pub use plugin::{Plugin, State};

// Shared error / result aliases used throughout the crate. `nova::Error` is
// already a tagged-enum serializable error; we just re-name it for ergonomics.
pub type Error = nova::Error;
pub type Result<T, E = Error> = std::result::Result<T, E>;
