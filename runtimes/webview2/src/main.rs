// carbon-native runtime — single Rust binary that:
//   - opens a tao window
//   - attaches a wry webview (loads UI from disk OR Vite dev server)
//   - runs shell.js in rquickjs (PrimJS-class engine)
//   - bridges webview ↔ shell via wry's ipc handler + JSON envelope
//   - watches src/ for changes; hot-swaps shell.js, fires HMR signal to UI
//
// Architecture (per CARBON_ARCHITECTURE.md):
//   Main thread     : tao EventLoop + wry WebView + rquickjs Runtime
//   Worker thread   : tokio runtime + file watcher
//   Webview         : real CSS / DOM / Solid via system webview
//
// v0.1 scope: hello-world that proves the architecture end-to-end.
// Capabilities, plugins, layered bundles, signing, installers come in v0.2+.

use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;
use tracing::{debug, error, info, warn};
use wry::{WebView, WebViewBuilder};

// Shared invariants: carbon.toml schema, IPC envelope, rquickjs Shell + capability imports.
use carbon_core::{config, ipc, shell};

mod watch;

#[derive(Debug, Clone)]
pub enum UserEvent {
    /// Shell file changed on disk — re-load shell.js.
    ShellChanged,
    /// IPC message from the webview, JSON-string body.
    IpcFromWebview(String),
    /// External request to quit.
    Quit,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "carbon_runtime=info,wry=warn".into()),
        )
        .init();

    // CLI: carbon-runtime <project-dir> [--dev]
    let args: Vec<String> = std::env::args().collect();
    let project_dir = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap());
    let dev_mode = args.iter().any(|a| a == "--dev");
    let project_dir = project_dir.canonicalize().context("project dir")?;

    info!(
        "carbon-runtime v{} starting in {}",
        env!("CARGO_PKG_VERSION"),
        if dev_mode { "DEV" } else { "RELEASE" }
    );
    info!("project = {}", project_dir.display());

    let cfg = config::Config::load(&project_dir).context("loading carbon.toml")?;
    info!("app = {} v{}", cfg.app.name, cfg.app.version);

    // EventLoop with a custom UserEvent type so the file watcher + IPC handler
    // can post events that the main loop processes.
    let event_loop: EventLoop<UserEvent> =
        EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Build the window.
    let window = WindowBuilder::new()
        .with_title(cfg.app.window.title.clone().unwrap_or(cfg.app.name.clone()))
        .with_inner_size(tao::dpi::LogicalSize::new(
            cfg.app.window.width as f64,
            cfg.app.window.height as f64,
        ))
        .with_resizable(cfg.app.window.resizable)
        .with_decorations(cfg.app.window.decorations)
        .build(&event_loop)
        .context("building window")?;

    // Build the JS shell runtime.
    let shell = Arc::new(Mutex::new(shell::Shell::new()?));
    shell::register_capability_imports(&shell, &cfg)?;

    // Load shell.js — in dev mode from project_dir/src/shell.js;
    // in release mode from the bundled location.
    // Prefer dist/shell.js (the build output) in either mode; fall back to shell.js.
    let shell_path = {
        let dist = project_dir.join("dist/shell.js");
        if dist.exists() { dist } else { project_dir.join("shell.js") }
    };

    if shell_path.exists() {
        if let Err(e) = shell.lock().unwrap().load_file(&shell_path) {
            warn!("shell.js load failed (will retry on hot-reload): {e}");
        } else {
            info!("shell.js loaded ({})", shell_path.display());
        }
    } else {
        warn!("no shell.js at {} — UI-only mode", shell_path.display());
    }

    // Spawn file watcher in dev mode.
    if dev_mode {
        let watch_dir = project_dir.join("src");
        if watch_dir.exists() {
            watch::spawn(watch_dir, proxy.clone())?;
            info!("dev mode: watching src/ for changes");
        }
    }

    // Build the webview.
    let proxy_for_ipc = proxy.clone();
    let url = if dev_mode {
        // In dev mode, expect Vite dev server at this URL.
        cfg.app
            .dev_url
            .clone()
            .unwrap_or_else(|| "http://localhost:5173/".into())
    } else {
        // In release mode, load index.html from the bundled UI. WebView2 rejects
        // the `\\?\` UNC-extended prefix, so strip it and normalize separators.
        let ui_index = project_dir.join("dist/ui/index.html");
        let s = ui_index.display().to_string();
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
        let s = s.replace('\\', "/");
        format!("file:///{}", s.trim_start_matches('/'))
    };

    info!("loading webview: {}", url);

    let webview = WebViewBuilder::new()
        .with_url(&url)
        .with_ipc_handler(move |req| {
            let body = req.body().to_string();
            let _ = proxy_for_ipc.send_event(UserEvent::IpcFromWebview(body));
        })
        .with_devtools(dev_mode)
        .build(&window)
        .context("building webview")?;

    let webview = Arc::new(webview);

    // Run the event loop.
    let shell_for_loop = shell.clone();
    let webview_for_loop = webview.clone();
    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                info!("window close requested, exiting");
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::ShellChanged) => {
                info!("shell.js changed; hot-reloading");
                let t0 = std::time::Instant::now();
                if let Err(e) = shell_for_loop.lock().unwrap().load_file(&shell_path) {
                    error!("shell hot-reload failed: {e}");
                } else {
                    let dt = t0.elapsed();
                    info!("shell hot-reloaded in {:.1}ms", dt.as_secs_f64() * 1000.0);
                    // Notify the webview so it can refresh affected RPCs.
                    let _ = webview_for_loop.evaluate_script(
                        "window.dispatchEvent(new CustomEvent('carbon:shell-reloaded'));"
                    );
                }
            }
            Event::UserEvent(UserEvent::IpcFromWebview(body)) => {
                debug!("ipc <- webview: {body}");
                let response = ipc::dispatch(&shell_for_loop, &body);
                let response_json = match serde_json::to_string(&response) {
                    Ok(s) => s,
                    Err(_) => "{\"error\":\"serialize\"}".into(),
                };
                // Send response back to webview.
                let escaped = serde_json::to_string(&response_json).unwrap_or_default();
                let script = format!(
                    "window.dispatchEvent(new MessageEvent('carbon:ipc',{{data:{}}}));",
                    escaped
                );
                let _ = webview_for_loop.evaluate_script(&script);
            }
            Event::UserEvent(UserEvent::Quit) => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
