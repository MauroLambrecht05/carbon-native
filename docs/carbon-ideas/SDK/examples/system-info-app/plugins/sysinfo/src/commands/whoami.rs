//! `whoami` — host fact summary.
//!
//! Demonstrates an async command with an *optional* permission. If
//! `net.http` was granted we enrich the response with GeoIP; if not,
//! the `geo` field is `null` and the rest of the data is unaffected.
//! The pattern — branch on `Capabilities`, never panic on absence — is
//! the right way to handle every optional capability.

use carbon_plugin::{command, Call};
use serde::Serialize;
use tracing::debug;

use crate::{Error, Result, State};

#[derive(Debug, Serialize)]
pub struct HostInfo {
    pub os: &'static str,
    pub arch: &'static str,
    pub hostname: String,
    pub cores: u32,
    pub memory_mb: u64,
    pub geo: Option<Geo>,
}

#[derive(Debug, Serialize)]
pub struct Geo {
    pub country: String,
    pub city: String,
}

#[command]
pub async fn whoami(call: &Call) -> Result<HostInfo> {
    let _state = call.state::<State>();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    let hostname = read_hostname().unwrap_or_else(|_| "unknown".into());

    let geo = match call.capabilities().net_http.as_ref() {
        Some(token) => match fetch_geo(token).await {
            Ok(g) => Some(g),
            Err(e) => { debug!(?e, "geo fetch failed; returning null"); None }
        },
        None => None,
    };

    Ok(HostInfo {
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        hostname,
        cores,
        memory_mb: estimate_memory_mb(),
        geo,
    })
}

fn read_hostname() -> Result<String> {
    // hostname() in std isn't stable. On real plugins use the `hostname`
    // crate or platform calls. For the example we read $HOSTNAME and
    // fall back to `gethostname`-style env var.
    Ok(std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .map_err(|_| Error::Internal("no HOSTNAME or COMPUTERNAME".into()))?)
}

fn estimate_memory_mb() -> u64 {
    // Linux: read MemTotal from /proc/meminfo.
    #[cfg(target_os = "linux")]
    if let Ok(s) = std::fs::read_to_string("/proc/meminfo") {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                if let Some(kb) = rest.split_whitespace().next().and_then(|x| x.parse::<u64>().ok()) {
                    return kb / 1024;
                }
            }
        }
    }
    // Fallback: stub. Replace with sysctl/Pdh in production.
    8 * 1024
}

async fn fetch_geo(_token: &carbon_plugin::caps::NetHttp) -> Result<Geo> {
    // Real impl would issue a reqwest GET. We stub so the example
    // doesn't take a hard dep on reqwest just to demonstrate the
    // capability-token plumbing.
    //
    //   let body: serde_json::Value = reqwest::Client::new()
    //       .get("https://ipapi.co/json/")
    //       .send().await?.error_for_status()?.json().await?;
    //   let country = body["country_name"].as_str().unwrap_or("?").to_string();
    //   let city    = body["city"].as_str().unwrap_or("?").to_string();
    //   Ok(Geo { country, city })
    Ok(Geo { country: "Demoland".into(), city: "Carbon City".into() })
}
