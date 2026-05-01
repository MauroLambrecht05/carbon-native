//! Plugin-wide state.
//!
//! Held by the host on the plugin's behalf and passed to every command
//! via `Call::state::<State>()`. The host requires `Send + Sync` because
//! commands can run concurrently on the plugin's tokio runtime.
//!
//! `State` is rebuilt on every dlopen unless the plugin opts into
//! hot-reload preservation by serialising/deserialising a `Snapshot`
//! through `Persist`. The default below preserves only the call counter
//! — extend with the fields whose continuity matters to your plugin.

use std::sync::atomic::{AtomicU64, Ordering};

use carbon_plugin::{persist, Context, Persist, PersistError};
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::config::Config;

/// Long-lived state for {{plugin_name}}. One instance per plugin load.
pub struct State {
    /// Validated `[config]` from `plugin.toml`.
    pub config: Config,
    /// Per-process call counter, incremented at every command entry.
    /// Atomic so commands don't have to take a lock in their hot path.
    calls: AtomicU64,
}

/// Bytes-shaped view of `State` used by hot-reload preservation.
/// Kept as a separate type so the on-wire shape is explicit and
/// schema-versioned independently of the runtime struct.
#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    /// On-disk schema version. Bump when the shape changes; old
    /// versions surface as `PersistError::SchemaMismatch` and the host
    /// falls back to a fresh init.
    pub schema: u32,
    pub calls: u64,
}

impl State {
    const SNAPSHOT_SCHEMA: u32 = 1;

    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config, calls: AtomicU64::new(0) }
    }

    /// Rebuild state from a hot-reload snapshot. Only the caller
    /// (`init` in `lib.rs`) should ever invoke this.
    pub(crate) fn restore(config: Config, snapshot: Snapshot) -> Self {
        Self { config, calls: AtomicU64::new(snapshot.calls) }
    }

    /// Increment and return the per-process call counter.
    pub fn tick(&self) -> u64 {
        self.calls.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Read-only count, mostly for tests and `ping`.
    #[must_use]
    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }
}

#[persist]
impl Persist for State {
    type Snapshot = Snapshot;

    fn save(&self) -> std::result::Result<Snapshot, PersistError> {
        Ok(Snapshot { schema: Self::SNAPSHOT_SCHEMA, calls: self.calls.load(Ordering::Relaxed) })
    }

    fn load_into(snapshot: Snapshot) -> std::result::Result<Snapshot, PersistError> {
        if snapshot.schema != Self::SNAPSHOT_SCHEMA {
            return Err(PersistError::SchemaMismatch {
                expected: Self::SNAPSHOT_SCHEMA,
                found: snapshot.schema,
            });
        }
        Ok(snapshot)
    }
}

/// Called when the host suspends the plugin (app backgrounded).
/// The default does nothing — react if you hold network connections,
/// poll loops, or other resources that should pause.
pub fn on_suspend(_cx: &mut Context) {
    debug!(plugin = "{{plugin_name}}", "suspend");
}

/// Called when the host resumes the plugin.
pub fn on_resume(_cx: &mut Context) {
    debug!(plugin = "{{plugin_name}}", "resume");
}

/// Called once before `dlclose`. Last-chance flush. The runtime is
/// still alive here — async work can be awaited synchronously via
/// `cx.block_on`. Do not panic.
pub fn on_unload(cx: &mut Context) {
    if let Some(state) = cx.try_state::<State>() {
        info!(
            plugin = "{{plugin_name}}",
            calls = state.calls(),
            "unloading"
        );
    }
}
