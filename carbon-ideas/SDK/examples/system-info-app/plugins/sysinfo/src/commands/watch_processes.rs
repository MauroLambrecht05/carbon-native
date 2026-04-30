//! `watch_processes` — streaming command. Returns a
//! `Handle<ProcessWatcher>`; the TS side iterates `handle.events()`
//! and disposes when it's done. The handle's Drop flips the
//! cancellation token and the runtime task exits at its next tick.

use carbon_plugin::{command, Call, Handle};
use serde::Deserialize;

use crate::handles::ProcessWatcher;
use crate::{Error, Result, State};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Args {
    /// 1..64 — the host validates against `[handles.types.ProcessWatcher]`
    /// limits but we sanity-check for nicer error messages.
    #[serde(default)]
    pub top_n: Option<u32>,
    /// Period between snapshots, ms. Floors at 250 to avoid hammering.
    #[serde(default)]
    pub interval_ms: Option<u64>,
}

#[command]
pub fn watch_processes(call: &Call, args: Args) -> Result<Handle<ProcessWatcher>> {
    let state = call.state::<State>();
    let top_n = args.top_n.unwrap_or(state.config.top_n_default) as usize;
    if !(1..=64).contains(&top_n) {
        return Err(Error::BadArgs("top_n must be 1..=64".into()));
    }
    let interval_ms = args.interval_ms.unwrap_or(state.config.sample_interval_ms);

    let (watcher, rx) = ProcessWatcher::start(call.runtime(), top_n, interval_ms);
    // `register_streaming` ties the handle's lifetime to the rx half
    // automatically — when the host releases the handle (TS dispose),
    // the rx is dropped and the task observes its tx error.
    Ok(call.register_streaming_handle(watcher, rx))
}
