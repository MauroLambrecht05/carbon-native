//! `ProcessWatcher` — a streaming handle returned by
//! `watch_processes`. Owns a tokio task that polls the platform
//! sampler at the configured interval and pushes snapshots out
//! through a bounded channel; the TS side iterates the channel via
//! the streaming-handle protocol (`handle.events()`).
//!
//! The sharp edges this demonstrates:
//!
//! - **Cancellation**: dropping the handle (TS dispose) flips a
//!   token; the task observes it and exits, the channel closes,
//!   the iterator on the TS side ends.
//! - **Backpressure**: the channel is bounded — if the TS side
//!   stops consuming, sends fail and we log + drop. Real plugins
//!   may prefer to coalesce.
//! - **Drop semantics**: synchronous `Drop` flips the token; the
//!   actual task teardown happens asynchronously on the runtime.
//!   The handle's `describe` for devtools shows whether the task
//!   has actually exited yet.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use carbon_plugin::{HandleType, RuntimeHandle};
use serde::Serialize;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::sampler::{sample_processes, ProcessRow};

/// Frame format pushed to the TS side. `kind` is a string so we can
/// add `error` / `paused` variants later without breaking subscribers.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WatcherFrame {
    Snapshot { rows: Vec<ProcessRow> },
}

/// The TS-visible handle. `HandleType` registers the type tag with
/// the host (matching `[handles.types.ProcessWatcher]` in plugin.toml).
pub struct ProcessWatcher {
    cancel: CancellationToken,
    alive: Arc<AtomicBool>,
}

/// Tx half retained inside the runtime task; bounded so a slow TS
/// consumer doesn't grow our memory unboundedly.
pub type WatcherTx = mpsc::Sender<WatcherFrame>;

impl HandleType for ProcessWatcher {
    const TAG: &'static str = "ProcessWatcher";

    fn describe(&self) -> String {
        let live = self.alive.load(Ordering::Relaxed);
        format!("ProcessWatcher (alive={live})")
    }
}

impl Drop for ProcessWatcher {
    fn drop(&mut self) {
        self.cancel.cancel();
        // The runtime task observes the token and exits in O(interval)
        // worst case; this Drop returns synchronously.
    }
}

impl ProcessWatcher {
    pub fn start(rt: &RuntimeHandle, top_n: usize, interval_ms: u64) -> (Self, mpsc::Receiver<WatcherFrame>) {
        let cancel = CancellationToken::new();
        let alive = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel::<WatcherFrame>(8);

        let cancel_t = cancel.clone();
        let alive_t = alive.clone();
        rt.spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(interval_ms.max(250)));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    biased;
                    _ = cancel_t.cancelled() => break,
                    _ = tick.tick() => {
                        match sample_processes(top_n).await {
                            Ok(rows) => {
                                if tx.try_send(WatcherFrame::Snapshot { rows }).is_err() {
                                    // TS consumer is behind; backpressure
                                    // policy here is "drop the frame";
                                    // we increment a counter so devtools
                                    // can show it.
                                    carbon_plugin::metric_counter!("sysinfo.watcher.dropped_frames", 1);
                                }
                            }
                            Err(e) => {
                                tracing::warn!(?e, "sample_processes failed");
                            }
                        }
                    }
                }
            }
            alive_t.store(false, Ordering::Relaxed);
        });

        (Self { cancel, alive }, rx)
    }
}
