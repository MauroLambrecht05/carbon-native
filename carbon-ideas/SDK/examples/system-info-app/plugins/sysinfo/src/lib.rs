//! sysinfo — Carbon SDK reference plugin.
//!
//! Demonstrates every meaningful surface of the SDK at once:
//!
//! - **Required + optional permissions** with graceful degradation.
//! - **Async commands** (`whoami` calls into reqwest behind a feature
//!   flag we keep stubbed; the real implementation is straightforward).
//! - **A streaming command** returning a `Handle<ProcessWatcher>`.
//! - **A periodic event** (`cpu_sample`) emitted from a runtime task
//!   started in `init` and stopped on `on_unload`.
//! - **A devtools panel** registered via the `devtools.panel` capability.
//! - **Hot-reload state preservation** — the cpu sample history is
//!   serialised across reload so the sparkline doesn't blink.

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod commands;
pub mod config;
pub mod error;
pub mod events;
pub mod handles;
pub mod sampler;
pub mod state;

use carbon_plugin::{entry, lifecycle, Capabilities, Context};
use tracing::{info, warn};

pub use error::{Error, Result};
pub use state::State;

#[entry]
fn init(cx: &mut Context) -> Result<()> {
    let caps = cx.capabilities();
    require_caps(&caps)?;

    let cfg = config::Config::from_context(cx)?;

    // Restore from a hot-reload snapshot if one is around — otherwise
    // start fresh. The snapshot also carries the recent cpu samples so
    // the UI graph is continuous across reload.
    let state = match cx.persisted_state::<state::Snapshot>()? {
        Some(snap) => {
            info!("sysinfo: restoring from hot-reload snapshot");
            State::restore(cfg, snap)
        }
        None => State::new(cfg),
    };
    cx.set_state(state);

    commands::register(cx)?;

    // Periodic CPU sampler — a long-running task on the plugin's
    // tokio runtime. Cancellation is via `state.shutdown` token; on
    // unload we flip it and the task exits at the next `tokio::select`.
    let token = cx.state::<State>().shutdown.clone();
    let interval = cx.state::<State>().config.sample_interval_ms;
    let cx_for_emit = cx.handle();
    cx.runtime().spawn(async move {
        sampler::run_sampler(cx_for_emit, token, interval).await;
    });

    if let Some(panel) = caps.devtools_panel.clone() {
        cx.register_panel(&panel, commands::panel::descriptor())?;
    }

    lifecycle::on_suspend(cx, state::on_suspend);
    lifecycle::on_resume(cx, state::on_resume);
    lifecycle::on_unload(cx, state::on_unload);

    info!(version = env!("CARGO_PKG_VERSION"), "sysinfo loaded");
    events::ready(cx)?;
    Ok(())
}

fn require_caps(caps: &Capabilities) -> Result<()> {
    let required = ["os.info", "fs.read"];
    if let Some(missing) = caps.missing_required(&required) {
        warn!(missing = ?missing, "sysinfo: required capability missing");
        return Err(Error::PermissionDenied(missing.join(", ")));
    }
    Ok(())
}
