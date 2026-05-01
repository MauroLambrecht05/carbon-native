//! Devtools panel. Renders a Table widget showing the most recent
//! process snapshot. Refresh rate comes from `[devtools].panel.refresh_ms`
//! in plugin.toml.
//!
//! The render fn is just an ordinary command with a fixed shape. The
//! host invokes it on the configured cadence; we keep it cheap by
//! reading from `State::samples` (already populated by the sampler
//! task) instead of re-running platform queries.

use carbon_plugin::devtools::{Panel, PanelData, Table};
use carbon_plugin::{command, Call};

use crate::{Result, State};

pub fn descriptor() -> Panel {
    Panel { id: "sysinfo.processes", title: "Processes", render: render_panel }
}

#[command]
pub fn render_panel(call: &Call) -> Result<PanelData> {
    let state = call.state::<State>();
    let samples = state.snapshot_samples();
    let last = samples.last().copied().unwrap_or(0.0);
    let avg = if samples.is_empty() {
        0.0
    } else {
        samples.iter().copied().sum::<f32>() / samples.len() as f32
    };

    Ok(PanelData::Table(Table {
        columns: vec!["metric".into(), "value".into()],
        rows: vec![
            row(&["cpu (last)",   &format!("{:.1}%", last * 100.0)]),
            row(&["cpu (avg)",    &format!("{:.1}%", avg  * 100.0)]),
            row(&["samples",      &samples.len().to_string()]),
        ],
    }))
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|s| s.to_string()).collect()
}
