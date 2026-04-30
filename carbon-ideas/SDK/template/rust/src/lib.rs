//! {{plugin_name}} — Carbon native plugin (Rust).
//!
//! Crate layout:
//!
//! - `lib.rs`      — entry point and command registration.
//! - `state.rs`    — plugin-wide state held across calls (Send + Sync).
//! - `config.rs`   — typed view of the `[config]` block in plugin.toml.
//! - `error.rs`    — plugin error type, mapped to host error replies.
//! - `events.rs`   — typed wrappers around `Context::emit`.
//! - `commands/`   — one file per command handler.
//! - `handles/`    — long-lived resources surfaced to TS via Handle<T>.
//! - `abi/`        — manual ABI glue (see docs/01-plugin-abi.md).
//!
//! The crate ships as both a `cdylib` (loaded by the host at runtime)
//! and an `rlib` so `tests/integration.rs` and `carbon-plugin-test` can
//! drive the same code path without going through dlopen.

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod commands;
pub mod config;
pub mod error;
pub mod events;
pub mod handles;
pub mod state;

mod abi;

use carbon_plugin::{entry, lifecycle, Capabilities, Context};
use tracing::{info, warn};

pub use error::{Error, Result};
pub use state::State;

/// Plugin entry — invoked once when the host loads the .dll.
///
/// Order matters:
///
/// 1. Negotiate permissions: refuse to load if a *required* capability is
///    missing; degrade if an *optional* one is.
/// 2. Parse `[config]` into a typed struct (the host has already
///    validated against the schema, but we map TOML into our shape).
/// 3. Build initial state — or restore from a hot-reload snapshot.
/// 4. Register commands.
/// 5. Install lifecycle hooks (suspend/resume/unload).
/// 6. Emit `ready` so any TS code waiting on us knows we're up.
#[entry]
fn init(cx: &mut Context) -> Result<()> {
    let caps = cx.capabilities();
    check_required_permissions(&caps)?;

    let cfg = config::Config::from_context(cx)?;

    let state = match cx.persisted_state::<state::Snapshot>()? {
        Some(snapshot) => {
            info!(plugin = "{{plugin_name}}", "restoring from hot-reload snapshot");
            State::restore(cfg, snapshot)
        }
        None => State::new(cfg),
    };
    cx.set_state(state);

    commands::register(cx)?;

    lifecycle::on_suspend(cx, state::on_suspend);
    lifecycle::on_resume(cx, state::on_resume);
    lifecycle::on_unload(cx, state::on_unload);

    info!(plugin = "{{plugin_name}}", version = env!("CARGO_PKG_VERSION"), "loaded");
    events::ready(cx)?;
    Ok(())
}

/// Surface a structured failure if a required permission is missing.
/// Optional permissions are tolerated here; commands that need them
/// check `Call::capabilities()` and return `Error::PermissionDenied`.
fn check_required_permissions(caps: &Capabilities) -> Result<()> {
    // Edit this match as you add required permissions to plugin.toml.
    // Keeping it explicit (rather than reading [permissions.required]
    // dynamically) means the compiler tells you when you've forgotten
    // to wire one up at runtime.
    if let Some(missing) = caps.missing_required(&[]) {
        warn!(missing = ?missing, "required permission absent");
        return Err(Error::PermissionDenied(missing.join(", ")));
    }
    Ok(())
}
