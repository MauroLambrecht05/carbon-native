use carbon_plugin::Context;
use serde::Deserialize;

use crate::Result;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_interval")]
    pub sample_interval_ms: u64,
    #[serde(default = "default_top_n")]
    pub top_n_default: u32,
}

fn default_interval() -> u64 { 1000 }
fn default_top_n() -> u32 { 8 }

impl Config {
    pub fn from_context(cx: &Context) -> Result<Self> {
        Ok(cx.config::<Self>()?)
    }
}
