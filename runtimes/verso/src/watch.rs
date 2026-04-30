// File watcher — debounced, posts ShellChanged events on a channel.
// The verso backend doesn't use a tao::EventLoopProxy because the verso
// controller manages its own winit event loop in the child process; we run
// the main loop on a crossbeam channel instead.

use anyhow::{anyhow, Result};
use crossbeam_channel::Sender;
use notify_debouncer_mini::new_debouncer;
use std::path::PathBuf;
use std::time::Duration;

use crate::UserEvent;

pub fn spawn(watch_dir: PathBuf, tx: Sender<UserEvent>) -> Result<()> {
    std::thread::Builder::new()
        .name("carbon-watch".into())
        .spawn(move || {
            if let Err(e) = run(watch_dir, tx) {
                tracing::error!("watch thread died: {e}");
            }
        })
        .map_err(|e| anyhow!("spawn watch thread: {e}"))?;
    Ok(())
}

fn run(watch_dir: PathBuf, tx: Sender<UserEvent>) -> Result<()> {
    let (notify_tx, notify_rx) = std::sync::mpsc::channel();
    let mut deb = new_debouncer(Duration::from_millis(50), notify_tx)
        .map_err(|e| anyhow!("debouncer: {e}"))?;
    deb.watcher()
        .watch(&watch_dir, notify::RecursiveMode::Recursive)
        .map_err(|e| anyhow!("watch: {e}"))?;

    tracing::info!("watching {}", watch_dir.display());

    while let Ok(events) = notify_rx.recv() {
        if let Ok(evs) = events {
            let relevant = evs.iter().any(|e| {
                e.path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| matches!(s, "ts" | "tsx" | "js" | "mjs"))
                    .unwrap_or(false)
            });
            if relevant {
                let _ = tx.send(UserEvent::ShellChanged);
            }
        }
    }
    Ok(())
}
