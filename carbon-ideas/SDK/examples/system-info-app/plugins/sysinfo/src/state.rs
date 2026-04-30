//! Plugin state.
//!
//! Held by the host across the plugin's lifetime; rebuilt on hot
//! reload from `Snapshot` so the user-visible CPU sparkline doesn't
//! blink to empty when the .dll changes on disk.

use std::sync::Mutex;

use carbon_plugin::{persist, Context, Persist, PersistError};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info};

use crate::config::Config;

const SNAPSHOT_SCHEMA: u32 = 1;
const HISTORY_LEN: usize = 64;

pub struct State {
    pub config: Config,

    /// Ring of recent CPU samples (0..1). Read by the devtools panel
    /// and serialised across hot reload. Mutex is fine: writes happen
    /// at the sample interval (1Hz default) and reads are
    /// snapshot-style.
    pub samples: Mutex<Vec<f32>>,

    /// Token flipped on `on_unload`; the sampler task selects on it
    /// to exit cleanly without leaking a thread.
    pub shutdown: CancellationToken,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema: u32,
    pub samples: Vec<f32>,
}

impl State {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            samples: Mutex::new(Vec::with_capacity(HISTORY_LEN)),
            shutdown: CancellationToken::new(),
        }
    }

    pub(crate) fn restore(config: Config, snap: Snapshot) -> Self {
        Self {
            config,
            samples: Mutex::new(snap.samples),
            shutdown: CancellationToken::new(),
        }
    }

    pub fn record_sample(&self, v: f32) {
        let mut g = self.samples.lock().unwrap();
        if g.len() == HISTORY_LEN {
            g.remove(0);
        }
        g.push(v);
    }

    pub fn snapshot_samples(&self) -> Vec<f32> {
        self.samples.lock().unwrap().clone()
    }
}

#[persist]
impl Persist for State {
    type Snapshot = Snapshot;

    fn save(&self) -> std::result::Result<Snapshot, PersistError> {
        Ok(Snapshot {
            schema: SNAPSHOT_SCHEMA,
            samples: self.samples.lock().unwrap().clone(),
        })
    }

    fn load_into(snap: Snapshot) -> std::result::Result<Snapshot, PersistError> {
        if snap.schema != SNAPSHOT_SCHEMA {
            return Err(PersistError::SchemaMismatch {
                expected: SNAPSHOT_SCHEMA,
                found: snap.schema,
            });
        }
        Ok(snap)
    }
}

pub fn on_suspend(cx: &mut Context) {
    debug!("sysinfo: suspend (sampler task continues; we accept the cost)");
    let _ = cx;
}

pub fn on_resume(_cx: &mut Context) {
    debug!("sysinfo: resume");
}

pub fn on_unload(cx: &mut Context) {
    if let Some(state) = cx.try_state::<State>() {
        info!("sysinfo: unloading; flipping sampler shutdown token");
        state.shutdown.cancel();
    }
}
