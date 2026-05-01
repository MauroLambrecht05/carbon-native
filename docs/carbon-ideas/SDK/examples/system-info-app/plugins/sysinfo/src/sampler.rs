//! Cross-platform CPU and process sampling.
//!
//! Real production code should use the `sysinfo` crate; we sample by
//! hand here so the example crate has no extra dependencies. Each
//! sampler returns "good enough" data for the UI demo:
//!
//! - **Linux**: parses `/proc/stat` for the CPU aggregate and
//!   `/proc/<pid>/stat` for per-process figures. Requires `fs.read`
//!   on `/proc/**`.
//! - **macOS / Windows**: returns synthetic, smoothly-varying data so
//!   the example builds and runs out of the box without platform
//!   APIs. Replace with `mach_host_processor_info` / `Pdh*`.
//!
//! The sampler task itself is platform-independent: it loops on a
//! tokio interval, asks the platform module for a value, records it,
//! and emits the event. Cancellation is via the `shutdown` token in
//! State.

use std::time::Duration;

use carbon_plugin::ContextHandle;
use tokio::time::interval;
use tokio_util::sync::CancellationToken;
use tracing::warn;

use crate::events::{cpu_sample_emit, CpuSample};
use crate::state::State;

pub async fn run_sampler(
    mut cx: ContextHandle,
    shutdown: CancellationToken,
    period_ms: u64,
) {
    let mut tick = interval(Duration::from_millis(period_ms.max(100)));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            biased;
            _ = shutdown.cancelled() => break,
            _ = tick.tick() => {
                let value = match sample_cpu_once().await {
                    Ok(v) => v,
                    Err(e) => { warn!(?e, "cpu sample failed"); continue; }
                };

                if let Some(state) = cx.try_state::<State>() {
                    state.record_sample(value);
                }
                let payload = CpuSample {
                    value,
                    ts: chrono_now_ms(),
                };
                if let Err(e) = cpu_sample_emit(&mut cx, payload) {
                    warn!(?e, "cpu_sample emit failed; bus full?");
                }
            }
        }
    }
}

/// One-shot sample. Returns 0..1.
pub async fn sample_cpu_once() -> std::io::Result<f32> {
    #[cfg(target_os = "linux")]
    {
        return linux::sample_cpu().await;
    }
    #[cfg(not(target_os = "linux"))]
    {
        // Smoothly-varying synthetic value so the sparkline looks
        // sensible. Replace with a real sampler in production.
        Ok(synthetic::next())
    }
}

/// Top-N processes by CPU. Returns at most `top_n` rows, never
/// allocates more than that. The shape mirrors what TS expects.
pub async fn sample_processes(top_n: usize) -> std::io::Result<Vec<ProcessRow>> {
    #[cfg(target_os = "linux")]
    {
        return linux::sample_processes(top_n).await;
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(synthetic::processes(top_n))
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub rss_mb: f32,
}

fn chrono_now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Mutex;
    use tokio::fs;

    use super::ProcessRow;

    static LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);

    pub async fn sample_cpu() -> std::io::Result<f32> {
        let stat = fs::read_to_string("/proc/stat").await?;
        // First line: `cpu user nice system idle iowait irq softirq ...`
        let line = stat.lines().next().unwrap_or_default();
        let nums: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|s| s.parse().ok())
            .collect();
        if nums.len() < 4 {
            return Ok(0.0);
        }
        let idle = nums[3];
        let total: u64 = nums.iter().sum();

        let (di, dt) = {
            let mut g = LAST.lock().unwrap();
            let prev = g.replace((idle, total));
            match prev {
                Some((pi, pt)) => (idle.saturating_sub(pi), total.saturating_sub(pt)),
                None => return Ok(0.0), // first sample — no delta yet
            }
        };

        if dt == 0 { return Ok(0.0); }
        let usage = 1.0 - (di as f32 / dt as f32);
        Ok(usage.clamp(0.0, 1.0))
    }

    pub async fn sample_processes(top_n: usize) -> std::io::Result<Vec<ProcessRow>> {
        // Real impl walks /proc/*/stat. We stub with an empty list to
        // keep the example small; the streaming command is interesting
        // for what it demonstrates (handles + streams), not for the
        // process numbers it returns.
        let _ = top_n;
        Ok(Vec::new())
    }
}

#[cfg(not(target_os = "linux"))]
mod synthetic {
    use std::sync::atomic::{AtomicU32, Ordering};

    static PHASE: AtomicU32 = AtomicU32::new(0);

    pub fn next() -> f32 {
        let p = PHASE.fetch_add(1, Ordering::Relaxed) as f32;
        // Slow sine + low-amplitude noise so it looks like a real CPU.
        let s = (p * 0.07).sin();
        let n = ((p * 13.0).sin() * 0.05).abs();
        ((s + 1.0) * 0.4 + n).clamp(0.0, 1.0)
    }

    pub fn processes(n: usize) -> Vec<super::ProcessRow> {
        const NAMES: &[&str] = &[
            "carbon-host", "node", "rustc", "code", "chrome",
            "kernel_task", "WindowServer", "syslogd",
        ];
        (0..n.min(NAMES.len()))
            .map(|i| super::ProcessRow {
                pid: 1000 + i as u32,
                name: NAMES[i].to_string(),
                cpu: ((next() * 100.0) - 30.0).max(0.0),
                rss_mb: 30.0 + (i as f32) * 12.5,
            })
            .collect()
    }
}
