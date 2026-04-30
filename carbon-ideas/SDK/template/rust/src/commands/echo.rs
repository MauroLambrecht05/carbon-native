//! `echo` — example command with arg/return types and a borrowed state ref.
//!
//! Demonstrates:
//! - typed `Args` deserialised from MessagePack
//! - a structured failure path using the plugin's `Error::BadArgs`
//! - reading config off `State` without a clone
//! - structured logging at debug level (compiled out in release)

use carbon_plugin::{command, Call};
use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::{Error, Result, State};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Args {
    /// Caller-supplied message. Validated to be non-empty so we get
    /// a structured BadArgs reply rather than panicking somewhere on
    /// `chars().count()` of nothing.
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct Reply {
    /// Echoes the configured greeting from `[config.schema]`.
    pub greeting: String,
    /// The original message, returned for symmetry.
    pub message: String,
    /// Char count (Unicode-aware), distinct from byte length.
    pub length: usize,
}

#[command]
pub fn echo(call: &Call, args: Args) -> Result<Reply> {
    if args.message.is_empty() {
        return Err(Error::BadArgs("message must be non-empty".into()));
    }

    let state = call.state::<State>();
    let n = state.tick();
    debug!(n, len = args.message.len(), "echo");

    Ok(Reply {
        greeting: state.config.greeting.clone(),
        length: args.message.chars().count(),
        message: args.message,
    })
}
