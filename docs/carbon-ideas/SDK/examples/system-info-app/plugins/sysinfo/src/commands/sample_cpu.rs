//! `sample_cpu` — one-shot CPU usage. Async because the underlying
//! reader is async (tokio::fs on Linux). Returns 0..1, not a
//! percentage; callers convert at the edge if they want "%".

use carbon_plugin::{command, Call};
use serde::Serialize;

use crate::{sampler, Result};

#[derive(Debug, Serialize)]
pub struct Sample {
    /// 0..1 fraction.
    pub value: f32,
}

#[command]
pub async fn sample_cpu(_call: &Call) -> Result<Sample> {
    let value = sampler::sample_cpu_once().await?;
    Ok(Sample { value })
}
