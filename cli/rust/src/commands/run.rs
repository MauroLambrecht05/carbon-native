//! `carbon run` — build (using cache) then spawn the runtime. Reuses the
//! `build` command's core, with `spawn_runtime=true`.

use anyhow::Result;

use super::build::{parse_args, run_with_args};

pub fn run(rest: &[String]) -> Result<i32> {
    let args = parse_args(rest);
    run_with_args(&args, /*spawn_runtime=*/ true)
}
