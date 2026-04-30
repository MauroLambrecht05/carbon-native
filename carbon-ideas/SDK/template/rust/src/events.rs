//! Typed wrappers around `Context::emit`.
//!
//! Keeping payload shapes in one place makes it easy to keep them in
//! sync with `[events]` in plugin.toml, and lets us declare them once:
//! the `event!` macro registers each name at compile time so a typo
//! becomes a build error rather than a runtime no-op.

use carbon_plugin::{event, Context};
use serde::Serialize;

use crate::Result;

/// Payload of the `ready` event.
///
/// `replay = "last"` in plugin.toml means the host caches the most
/// recent emission for new subscribers — TS code that subscribes
/// *after* the plugin loaded still gets the boot signal exactly once.
#[derive(Debug, Serialize)]
pub struct Ready {
    pub plugin: &'static str,
    pub version: &'static str,
}

event! {
    /// Fired once after `init()` succeeds.
    pub fn ready(cx, payload: Ready) -> "ready";
}

/// Convenience: emit the canonical `Ready` payload.
pub fn ready(cx: &mut Context) -> Result<()> {
    self::ready_emit(
        cx,
        Ready { plugin: "{{plugin_name}}", version: env!("CARGO_PKG_VERSION") },
    )?;
    Ok(())
}
