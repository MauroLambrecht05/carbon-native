//! Extension point: **`nova::ext::Commands`**.
//!
//! Exposes Rust functions to the TS host as `nova.plugins.<id>.<fn>`. Each
//! `#[nova::command]` method below becomes a typed function on the host
//! side, with arguments, return type, and permission requirement preserved
//! through codegen.
//!
//! ## Method dispatch
//!
//! When a TS caller does `nova.plugins.myPlugin.readClipboard()`, the
//! engine:
//!
//! 1. Looks up the `Commands` impl registered for plugin id `my-plugin`.
//! 2. Verifies the calling window's capabilities include the permission
//!    listed in `#[nova::command(permission = "...")]`.
//! 3. Deserializes args from JSON.
//! 4. Awaits the method on the engine runtime (never the renderer thread).
//! 5. Serializes the return value back to JS.
//!
//! ## Argument injection
//!
//! Method parameters can be:
//!   * Plain owned types (`String`, `u64`, `Vec<T>`, …) — from JSON.
//!   * `&self` — the plugin instance.
//!   * `&Window<'_>` — the calling window, for `emit` / capability lookup.
//!   * `&SetupContext<'_>` — read-only runtime context.
//!
//! All come from the engine's dependency-injection layer; you don't wire
//! anything up explicitly.

use nova::ext::{Commands, Window};

use crate::plugin::Plugin;
use crate::{Error, Result};

mod clipboard;

#[nova::extension]
impl Commands for Plugin {
    // ── read_clipboard ───────────────────────────────────────────────────
    /// Returns the current clipboard contents.
    /// Returns `Error::NotAvailable` if the clipboard is empty or holds
    /// non-text data.
    #[nova::command(permission = "allow-read-clipboard")]
    async fn read_clipboard(&self) -> Result<String> {
        clipboard::read(self.state()).await
    }

    // ── write_clipboard ──────────────────────────────────────────────────
    /// Writes UTF-8 text to the system clipboard. Emits `clipboard:changed`
    /// on success.
    #[nova::command(permission = "allow-write-clipboard")]
    async fn write_clipboard(&self, text: String, window: &Window<'_>) -> Result<()> {
        clipboard::write(self.state(), &text, window).await
    }

    // ── ping ─────────────────────────────────────────────────────────────
    /// Echoes its argument. Sync, no permission. Used by integration tests
    /// to confirm IPC plumbing is healthy.
    #[nova::command]
    fn ping(&self, message: String) -> Result<String> {
        Ok(message)
    }
}

// Smoke check: the engine's typed-error path expects this `Error` alias to
// resolve to `nova::Error`. If a refactor breaks that, this fails to compile
// before anyone runs the plugin.
#[allow(dead_code)]
const _: fn() = || {
    let _e: Error = nova::Error::Internal;
};
