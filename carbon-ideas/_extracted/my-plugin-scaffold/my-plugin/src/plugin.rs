//! Plugin struct and managed state.
//!
//! There is exactly one `Plugin` per crate, by convention. Extension trait
//! impls live in `src/extensions/<name>/mod.rs` and target this struct.

use std::sync::Arc;
use tokio::sync::Mutex;

use crate::platform::PlatformHandle;

// =============================================================================
// Plugin
// =============================================================================

/// The plugin's identity in the type system.
///
/// `#[nova::plugin]` does three things:
///
/// 1. Implements `nova::Plugin` — the engine's universal plugin trait — for
///    this struct, deriving the plugin id from `env!("CARGO_PKG_NAME")` so
///    folder name == package name == plugin id automatically.
/// 2. Registers the type with the engine's plugin inventory, so the host
///    binary discovers it at link time without requiring an explicit
///    `.plugin(...)` call.
/// 3. Generates a typed `Plugin::id()` and `Plugin::manifest()` accessor
///    pointing at the build-time-frozen `[package.metadata.nova]` block.
///
/// Construction is delegated to the engine — instances are created when the
/// host boots, not by user code. Use `Plugin::current()` from inside an
/// extension impl if you need the live handle.
#[nova::plugin]
pub struct Plugin {
    state: Arc<State>,
}

impl Plugin {
    /// Called by the engine once during startup, after the runtime is
    /// available but before any extension method is invoked. Equivalent
    /// to "plugin constructor with side effects allowed."
    pub async fn create(ctx: &nova::ext::SetupContext<'_>) -> crate::Result<Self> {
        let platform = PlatformHandle::initialize(ctx).await?;
        Ok(Self {
            state: Arc::new(State {
                platform,
                last_clipboard: Mutex::new(None),
            }),
        })
    }

    /// Borrow the shared state. Cheap — just clones the `Arc`'s pointer.
    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }
}

// =============================================================================
// State
// =============================================================================

/// Aggregate state held for the entire app lifetime. Anything the plugin
/// needs to remember between extension method calls lives here.
///
/// `Send + Sync + 'static` is required by the engine. Use `tokio::sync`
/// primitives for interior mutability — the runtime is multi-threaded and
/// extension methods can fire concurrently.
pub struct State {
    /// Platform-specific resource handles. See `src/platform/`.
    pub(crate) platform: PlatformHandle,

    /// Last clipboard value the plugin observed, used to debounce
    /// `clipboard:changed` events.
    pub(crate) last_clipboard: Mutex<Option<String>>,
}
