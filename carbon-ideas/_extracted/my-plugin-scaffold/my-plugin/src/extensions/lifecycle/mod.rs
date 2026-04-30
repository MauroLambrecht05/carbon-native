//! Extension point: **`nova::ext::Lifecycle`**.
//!
//! Hooks into the engine's lifecycle. Implement only the methods you need;
//! every method has a do-nothing default. The trait is the *only* place
//! engine-internal events flow into the plugin without being wrapped in an
//! IPC roundtrip.
//!
//! ## Threading
//!
//! Every lifecycle method runs on the engine runtime. None run on the
//! renderer thread. `on_window_event` is on the hot path and must filter
//! aggressively — it's called per pointer-move on focused windows.

use nova::ext::Lifecycle;
use nova::ext::lifecycle::{ShutdownReason, WindowEvent};
use nova::ext::SetupContext;

use crate::plugin::Plugin;
use crate::Result;

#[nova::extension]
impl Lifecycle for Plugin {
    /// First call into this plugin after the engine is up. Spawn watchers
    /// and open OS handles here, not in `Plugin::create` — that runs before
    /// the runtime is fully wired.
    async fn on_load(&self, _ctx: &SetupContext<'_>) -> Result<()> {
        tracing::info!(plugin = self.id(), "loaded");
        Ok(())
    }

    /// Called for every window event in the host app. Return early on
    /// uninteresting variants — the engine doesn't filter for you.
    fn on_window_event(&self, event: &WindowEvent<'_>) {
        match event {
            WindowEvent::Focused(true) => {
                tracing::trace!("window focused — clipboard re-poll scheduled");
            }
            WindowEvent::CloseRequested => {
                tracing::debug!("window close requested");
            }
            _ => {}
        }
    }

    /// Last chance to flush before the plugin is dropped. The engine awards
    /// shutdown hooks a bounded budget; long-running flushes should already
    /// be in flight by the time this is called.
    async fn on_shutdown(&self, reason: ShutdownReason) {
        tracing::info!(?reason, plugin = self.id(), "shutting down");
    }
}
