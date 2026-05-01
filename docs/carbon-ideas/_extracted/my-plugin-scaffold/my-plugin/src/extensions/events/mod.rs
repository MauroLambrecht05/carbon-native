//! Extension point: **`nova::ext::Events`**.
//!
//! Declares the typed events this plugin can emit. The macro-driven impl
//! below is purely *declarative* — actual emission happens from inside
//! command handlers via `Window::emit`. Declaring an event here gives the
//! engine three things:
//!
//! 1. The payload type, so it can validate `emit` calls at compile time
//!    and serialize them at runtime.
//! 2. A name, so the TS subscription helper has something to listen for.
//! 3. A codegen anchor, so the host's generated `nova.plugins.d.ts` can
//!    expose `nova.plugins.myPlugin.onClipboardChanged(handler)`.
//!
//! ## Why payloads live in this file
//!
//! Wire types — anything that crosses the IPC boundary — are defined right
//! next to their event so the codegen can find them by walking one
//! `mod.rs`. Avoid scattering event payloads across the crate; they're
//! part of the public contract.

use serde::{Deserialize, Serialize};

use nova::ext::Events;

use crate::plugin::Plugin;

// =============================================================================
// Event payload types
// =============================================================================

/// Payload for `clipboard:changed`. Emitted after a successful clipboard
/// write *and* (when the watcher is enabled) when an external process
/// updates the clipboard while we're focused.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardChanged {
    pub contents: String,
    pub timestamp_ms: u64,
}

// =============================================================================
// Events impl
// =============================================================================

#[nova::extension]
impl Events for Plugin {
    /// One `#[nova::event(...)]` line per event. The macro registers the
    /// channel with the engine's event bus and contributes a typed
    /// `on<EventName>` helper to the generated TS surface.
    #[nova::event(name = "clipboard:changed", payload = "ClipboardChanged")]
    fn declare_clipboard_changed() {}
}
