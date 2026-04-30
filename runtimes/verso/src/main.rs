// carbon-native runtime (Verso/Servo backend)
//
//   - Spawns a pre-built `versoview.exe` child process via the `verso`
//     controller crate (no Servo source build required).
//   - Versoview owns the winit window + the Servo compositor.
//   - We talk to it over ipc-channel: NavigateTo, ExecuteScript, plus the
//     OnWebResourceRequested intercept that we use as the JS→host bridge.
//   - Same shell.js / rquickjs / hot-reload behaviour as the WebView2 build.
//
// Architecture:
//   Main thread     : crossbeam Receiver event loop, owns Shell + Controller
//   Watch thread    : notify-debouncer, posts ShellChanged
//   versoview.exe   : Servo + WebRender, all the heavy stuff
//
// IPC bridge wire format (identical envelope to the WebView2 build):
//   webview → host : fetch('https://__carbon_ipc__/<seq>', { method: POST, body: JSON({id, fn, args}) })
//   host → webview : controller.execute_script(window.dispatchEvent(new MessageEvent('carbon:ipc', { data: <json> })))

use anyhow::{Context, Result};
use crossbeam_channel::bounded;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tracing::{error, info, warn};
use verso::VersoBuilder;

// Shared invariants: carbon.toml schema, IPC envelope, rquickjs Shell + capability imports.
use carbon_core::{config, ipc, shell};

mod static_server;
mod watch;

#[derive(Debug, Clone)]
pub enum UserEvent {
    /// Shell file changed on disk — re-load shell.js.
    ShellChanged,
    /// Versoview reported the OS asked it to close.
    CloseRequested,
}

/// Returns a usable versoview executable path. Search order:
///   1. CARBON_VERSOVIEW env override (any path)
///   2. cache directory (LOCALAPPDATA / XDG_CACHE_HOME / HOME) — if a previous
///      run already extracted it, reuse.
///   3. versoview.exe alongside our own exe (uncompressed, dev / source build)
///   4. versoview.exe.zst alongside our own exe — extract to cache, then use.
///
/// The .zst -> cache extract pays ~150 ms once on first launch; subsequent
/// launches hit the OS file cache like a normal exe.
fn locate_versoview() -> Result<PathBuf> {
    let extension = if cfg!(windows) { ".exe" } else { "" };

    // 1. env override
    if let Ok(p) = std::env::var("CARBON_VERSOVIEW") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Ok(p);
        }
    }

    // 2. cache (only if exists; no extraction yet)
    let cache_path = versoview_cache_path()?;
    if cache_path.exists() {
        return Ok(cache_path);
    }

    // 3. uncompressed sibling — convenience for dev builds with CARBON_VERSO_NO_COMPRESS=1
    let self_exe = std::env::current_exe().context("current exe")?;
    let self_dir = self_exe.parent().ok_or_else(|| anyhow::anyhow!("no parent"))?;
    let plain = self_dir.join(format!("versoview{extension}"));
    if plain.exists() {
        return Ok(plain);
    }

    // 4. compressed sibling — extract to cache.
    let zst = self_dir.join(format!("versoview{extension}.zst"));
    if zst.exists() {
        info!(
            "extracting versoview.exe.zst -> {} (one-time, ~150 ms)",
            cache_path.display()
        );
        let t0 = std::time::Instant::now();
        extract_versoview_zst(&zst, &cache_path).context("extracting versoview.exe.zst")?;
        info!("versoview extracted in {:?}", t0.elapsed());
        return Ok(cache_path);
    }

    anyhow::bail!(
        "versoview executable not found: no cache at {}, no versoview.exe or versoview.exe.zst next to {}, and CARBON_VERSOVIEW unset",
        cache_path.display(),
        self_dir.display()
    );
}

fn versoview_cache_path() -> Result<PathBuf> {
    let extension = if cfg!(windows) { ".exe" } else { "" };
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                let mut p = std::path::PathBuf::from(h);
                p.push(".cache");
                p.into_os_string()
            })
        })
        .ok_or_else(|| anyhow::anyhow!("no cache base dir (LOCALAPPDATA/XDG_CACHE_HOME/HOME unset)"))?;
    let mut p = PathBuf::from(base);
    p.push("carbon-runtime-verso");
    p.push(env!("CARBON_VERSOVIEW_VERSION"));
    p.push(format!("versoview{extension}"));
    Ok(p)
}

fn extract_versoview_zst(zst_path: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).context("creating cache dir")?;
    }
    // Atomic-ish: write to .partial then rename. If two processes race, the
    // second rename overwrites; both end up with valid files.
    let partial = dst.with_extension("partial");
    {
        let input = std::fs::File::open(zst_path).context("opening .zst")?;
        let output = std::fs::File::create(&partial).context("creating .partial")?;
        let mut decoder =
            zstd::stream::Decoder::new(input).context("zstd decoder init")?;
        let mut writer = std::io::BufWriter::with_capacity(4 * 1024 * 1024, output);
        std::io::copy(&mut decoder, &mut writer).context("zstd decompress")?;
        std::io::Write::flush(&mut writer).context("flush")?;
    }
    std::fs::rename(&partial, dst).context("rename partial -> final")?;
    // Make sure it's executable on Unix (no-op on Windows).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(dst) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(dst, perms);
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "carbon_runtime_verso=info,verso=warn".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let project_dir = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap());
    let dev_mode = args.iter().any(|a| a == "--dev");
    let project_dir = project_dir.canonicalize().context("project dir")?;

    info!(
        "carbon-runtime-verso v{} starting in {}",
        env!("CARGO_PKG_VERSION"),
        if dev_mode { "DEV" } else { "RELEASE" }
    );
    info!("project = {}", project_dir.display());

    let cfg = config::Config::load(&project_dir).context("loading carbon.toml")?;
    info!("app = {} v{}", cfg.app.name, cfg.app.version);

    // Build shell + load shell.js.
    let shell = Arc::new(Mutex::new(shell::Shell::new()?));
    shell::register_capability_imports(&shell, &cfg)?;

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

    // Channel for events from any source -> main loop.
    let (tx, rx) = bounded::<UserEvent>(64);

    // File watcher in dev mode.
    if dev_mode {
        let watch_dir = project_dir.join("src");
        if watch_dir.exists() {
            watch::spawn(watch_dir, tx.clone())?;
            info!("dev mode: watching src/ for changes");
        }
    }

    // Compute the URL the webview should open.
    //
    // Servo refuses `<script type="module">` loaded from `file://` URLs as a
    // security policy ("Non-http scheme"). The Vite-built bundle is all ESM,
    // so file:// can't work. We spin up a tiny static-file HTTP server bound
    // to 127.0.0.1 on a random port and serve `dist/ui/`. This also makes
    // absolute `/assets/...` paths resolve correctly, so the example apps
    // need no changes.
    let url_str = if dev_mode {
        cfg.app
            .dev_url
            .clone()
            .unwrap_or_else(|| "http://localhost:5173/".into())
    } else {
        let ui_root = project_dir.join("dist/ui");
        if !ui_root.exists() {
            anyhow::bail!("missing dist/ui at {}", ui_root.display());
        }
        let port = static_server::spawn(ui_root.clone())
            .context("starting static http server")?;
        info!("serving {} at http://127.0.0.1:{port}/", ui_root.display());
        format!("http://127.0.0.1:{port}/")
    };
    info!("loading webview: {}", url_str);
    let url = url::Url::parse(&url_str).context("parsing webview URL")?;

    // The user script that gives the webview JS a __carbon_invoke helper which
    // posts via fetch to the IPC sentinel host that we intercept on the Rust
    // side. Same envelope as the WebView2 build's wry IPC.
    let user_script_src = include_str!("inject.js").to_string();

    // Locate versoview and spawn it.
    let verso_path = locate_versoview().context("locating versoview")?;
    info!("versoview = {}", verso_path.display());

    let title = cfg
        .app
        .window
        .title
        .clone()
        .unwrap_or_else(|| cfg.app.name.clone());

    let inner_size = dpi::PhysicalSize::new(cfg.app.window.width, cfg.app.window.height);

    let controller = VersoBuilder::new()
        .with_panel(false)
        .inner_size(dpi::Size::Physical(inner_size))
        .visible(true)
        .focused(true)
        .decorated(cfg.app.window.decorations)
        .title(title)
        .user_scripts([verso::UserScript::from(user_script_src)])
        .build(&verso_path, url);
    let controller = Arc::new(controller);
    info!("versoview spawned");

    // Listen on close.
    let tx_close = tx.clone();
    if let Err(e) = controller.on_close_requested(move || {
        let _ = tx_close.send(UserEvent::CloseRequested);
    }) {
        warn!("on_close_requested failed: {e:?}");
    }

    // Probe: schedule a one-shot test fetch from inside the page after 4s,
    // to force-trigger the IPC bridge without depending on the page's own
    // JS being executed correctly.
    if std::env::var("CARBON_VERSO_PROBE_IPC").is_ok() {
        let controller_for_probe: Arc<verso::VersoviewController> = controller.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            let probe = r#"
                (async function () {
                  async function call(fn, args, id) {
                    const envelope = JSON.stringify({ id: id, fn: fn, args: args || [] });
                    const r = await fetch('https://carbon-ipc.invalid/' + id, {
                      method: 'POST',
                      headers: {
                        'content-type': 'application/json',
                        'x-carbon-body': encodeURI(envelope),
                      },
                    });
                    return await r.text();
                  }
                  try {
                    console.log('[carbon-probe] testing appInfo...');
                    console.log('[carbon-probe] appInfo -> ' + (await call('appInfo', [], 1001)));
                    console.log('[carbon-probe] testing listNotes...');
                    console.log('[carbon-probe] listNotes -> ' + (await call('listNotes', [], 1002)));
                    console.log('[carbon-probe] testing writeNote...');
                    console.log('[carbon-probe] writeNote -> ' + (await call('writeNote', ['probe.txt','hello carbon-verso'], 1003)));
                    console.log('[carbon-probe] testing readNote...');
                    console.log('[carbon-probe] readNote -> ' + (await call('readNote', ['probe.txt'], 1004)));
                    console.log('[carbon-probe] testing listNotes after write...');
                    console.log('[carbon-probe] listNotes -> ' + (await call('listNotes', [], 1005)));
                    console.log('[carbon-probe] testing searchNotes...');
                    console.log('[carbon-probe] searchNotes -> ' + (await call('searchNotes', ['carbon'], 1006)));
                    console.log('[carbon-probe] testing deleteNote...');
                    console.log('[carbon-probe] deleteNote -> ' + (await call('deleteNote', ['probe.txt'], 1007)));
                    console.log('[carbon-probe] ALL OK');
                  } catch (e) {
                    console.error('[carbon-probe] failed: ' + (e && e.message));
                  }
                })();
            "#;
            if let Err(e) = controller_for_probe.execute_script(probe.to_string()) {
                tracing::error!("probe execute_script failed: {e:?}");
            }
        });
    }

    // The IPC bridge: intercept https://carbon-ipc.invalid/* requests,
    // dispatch to the shell, reply inline with a JSON envelope. Other
    // requests pass through (the loopback static server handles dist/ui
    // assets). The hostname must be RFC1123-valid (no underscores).
    let shell_for_bridge = shell.clone();
    if let Err(e) = controller.on_web_resource_requested(move |request, response| {
        let url_str = request.uri().to_string();
        if !url_str.contains("carbon-ipc.invalid") {
            response(None);
            return;
        }
        // Servo's WebResourceRequested message doesn't currently expose the
        // request body, so we read the X-Carbon-Body header (percent-encoded
        // JSON) that the inject.js helper sets. Same workaround tauri-
        // runtime-verso uses with its Tauri-VersoRuntime-Invoke-Body header.
        let body = if let Some(hv) = request.headers().get("x-carbon-body") {
            match hv.to_str() {
                Ok(s) => percent_encoding::percent_decode_str(s)
                    .decode_utf8_lossy()
                    .into_owned(),
                Err(_) => String::new(),
            }
        } else {
            String::new()
        };
        let resp_envelope = ipc::dispatch(&shell_for_bridge, &body);
        let resp_json = serde_json::to_string(&resp_envelope)
            .unwrap_or_else(|_| "{\"id\":0,\"error\":\"serialize\"}".into());
        let http_resp = http::Response::builder()
            .status(200)
            .header("Content-Type", "application/json")
            .header("Access-Control-Allow-Origin", "*")
            .body(resp_json.into_bytes())
            .unwrap();
        response(Some(http_resp));
    }) {
        warn!("on_web_resource_requested failed: {e:?}");
    }

    // Main event loop on this thread. Process ShellChanged + CloseRequested.
    info!("entering main event loop");
    while let Ok(event) = rx.recv() {
        match event {
            UserEvent::ShellChanged => {
                info!("shell.js changed; hot-reloading");
                let t0 = std::time::Instant::now();
                if let Err(e) = shell.lock().unwrap().load_file(&shell_path) {
                    error!("shell hot-reload failed: {e}");
                } else {
                    let dt = t0.elapsed();
                    info!("shell hot-reloaded in {:.1}ms", dt.as_secs_f64() * 1000.0);
                    if let Err(e) = controller
                        .execute_script(
                            "window.dispatchEvent(new CustomEvent('carbon:shell-reloaded'));"
                                .to_string(),
                        )
                    {
                        warn!("notify webview of reload failed: {e:?}");
                    }
                }
            }
            UserEvent::CloseRequested => {
                info!("OS close requested, exiting");
                let _ = controller.exit();
                break;
            }
        }
    }

    info!("event loop exited");
    Ok(())
}
