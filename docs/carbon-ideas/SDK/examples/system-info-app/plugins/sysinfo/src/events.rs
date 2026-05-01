use carbon_plugin::{event, Context};
use serde::Serialize;

use crate::Result;

#[derive(Debug, Serialize)]
pub struct Ready {
    pub plugin: &'static str,
    pub version: &'static str,
}

event! {
    /// Fired once after init succeeds.
    pub fn ready(cx, payload: Ready) -> "ready";
}

#[derive(Debug, Serialize)]
pub struct CpuSample {
    /// 0..1 fraction; not a percentage.
    pub value: f32,
    /// Unix millis when sampled. Useful for the sparkline UI.
    pub ts: i64,
}

event! {
    /// 1Hz (configurable) CPU sample. `policy = "drop"` in the
    /// manifest, so a slow consumer just sees gaps in `seq`.
    pub fn cpu_sample(cx, payload: CpuSample) -> "cpu_sample";
}

pub fn ready(cx: &mut Context) -> Result<()> {
    self::ready_emit(
        cx,
        Ready { plugin: "sysinfo", version: env!("CARGO_PKG_VERSION") },
    )?;
    Ok(())
}
