//! Command registry. One submodule per command keeps lib.rs clean and
//! makes it easy to grep for `#[command]` when reviewing the plugin's
//! public surface.

use carbon_plugin::Context;

use crate::Result;

mod echo;
mod ping;

pub use echo::echo;
pub use ping::ping;

/// Register every command with the host. Called from `init()`.
///
/// The order doesn't matter — the host stores commands in a hash map.
/// Convention: alphabetical, so PRs that touch the registry produce
/// clean diffs.
pub fn register(cx: &mut Context) -> Result<()> {
    cx.register(echo)?;
    cx.register(ping)?;
    Ok(())
}
