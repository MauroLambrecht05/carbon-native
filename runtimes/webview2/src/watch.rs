// File watcher — debounced, posts ShellChanged events to the main loop.

use anyhow::{anyhow, Result};
use notify_debouncer_mini::new_debouncer;
use std::path::PathBuf;
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

use crate::UserEvent;

pub fn spawn(watch_dir: PathBuf, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    std::thread::Builder::new()
        .name("carbon-watch".into())
        .spawn(move || {
            if let Err(e) = run(watch_dir, proxy) {
                tracing::error!("watch thread died: {e}");
            }
        })
        .map_err(|e| anyhow!("spawn watch thread: {e}"))?;
    Ok(())
}

fn run(watch_dir: PathBuf, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut deb = new_debouncer(Duration::from_millis(50), tx)
        .map_err(|e| anyhow!("debouncer: {e}"))?;
    deb.watcher()
        .watch(&watch_dir, notify::RecursiveMode::Recursive)
        .map_err(|e| anyhow!("watch: {e}"))?;

    tracing::info!("watching {}", watch_dir.display());

    while let Ok(events) = rx.recv() {
        if let Ok(evs) = events {
            // Only fire on .ts/.tsx/.js changes; ignore everything else.
            let relevant = evs.iter().any(|e| {
                e.path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| matches!(s, "ts" | "tsx" | "js" | "mjs"))
                    .unwrap_or(false)
            });
            if relevant {
                let _ = proxy.send_event(UserEvent::ShellChanged);
            }
        }
    }
    Ok(())
}
