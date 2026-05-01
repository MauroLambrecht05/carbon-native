//! `ping` — health check. Returns "pong" and the current call count.
//!
//! The simplest possible command: synchronous, no args, no state
//! mutation beyond the auto-incremented counter. Useful as a load
//! smoke-test (`carbon dev` calls it once after every reload to
//! confirm the plugin came up clean) and as a copy-paste starter.

use carbon_plugin::{command, Call};
use serde::Serialize;

use crate::{Result, State};

#[derive(Debug, Serialize)]
pub struct Pong {
    /// Always the literal "pong". Cheap; lets clients sanity-check.
    pub message: &'static str,
    /// Per-process call counter; useful for confirming the host is
    /// hitting the same plugin instance you think it is.
    pub calls: u64,
}

#[command]
pub fn ping(call: &Call) -> Result<Pong> {
    let state = call.state::<State>();
    let calls = state.tick();
    Ok(Pong { message: "pong", calls })
}
