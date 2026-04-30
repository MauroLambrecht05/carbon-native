//! `carbon create` — stub matching `cli/src/commands/create.ts` (which itself
//! is a stub until templates ship). We just print the same warning.

use anyhow::Result;
use crate::log;

pub fn run(_rest: &[String]) -> Result<i32> {
    log::warn(
        "carbon create is not implemented yet. For now, copy examples/hello/ as a starting point.",
    );
    Ok(1)
}
