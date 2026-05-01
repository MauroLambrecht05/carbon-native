// carbon-mini v2 — webview-less desktop runtime POC.
//
// Pipeline:
//   tao window -> softbuffer surface -> tiny-skia paint into a pixmap ->
//   fontdue glyph rasterization for text -> blit into softbuffer.
//
// Solid (or any framework) drives the scene graph through host imports
// implemented in rquickjs. Layout is Taffy. No Skia/ICU.

use anyhow::{anyhow, Context, Result};
use rquickjs::context::intrinsic;
use rquickjs::{Context as JsContext, Function, Runtime as JsRuntime};
use std::cell::RefCell;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, MouseButton, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder};
use tao::window::WindowBuilder;

/// Profiling — optional frame zone markers.
/// When profiling feature is enabled, emits marker names for external profilers (Tracy, etc).
/// When disabled, compiles to nothing (zero overhead).
#[cfg(feature = "profiling")]
macro_rules! prof_zone {
    ($name:expr) => {
        if std::env::var_os("CARBON_MINI_PROFILING").is_some() {
            eprintln!("[prof-zone-start] {}", $name);
        }
    };
}
#[cfg(not(feature = "profiling"))]
macro_rules! prof_zone {
    ($name:expr) => {};
}

/// Emit a parseable timing line on stderr for the bench harness to grep.
/// Only enabled when CARBON_MINI_TIMING=1, so production runs are silent.
fn timing_log(phase: &str, since: Instant) {
    if std::env::var_os("CARBON_MINI_TIMING").is_some() {
        let ms = since.elapsed().as_secs_f64() * 1000.0;
        eprintln!("[carbon-mini-timing] phase={phase} elapsed_ms={ms:.2}");
    }
}

mod scene;
use scene::{PaintProps, Scene};

mod text;

#[cfg(feature = "gpu")]
mod material;
#[cfg(feature = "gpu")]
mod geometry;
#[cfg(feature = "gpu")]
mod uniforms;
#[cfg(feature = "gpu")]
mod executor;
#[cfg(feature = "gpu")]
mod gpu;

// Plugin loader infrastructure (Carbon plugin C ABI v1). Wired alongside the
// existing bake-in (audio, image, GPU canvas) for now; Agent 4 will migrate
// those into proper plugins. If carbon.toml has no [plugins] section, this
// is entirely dormant — no extra cost on the cold path.
mod host_exports;
mod plugin_loader;

// carbon-image: opt-in image loading (DISABLED in Phase 1A to save 0.8 MB).
// When enabled, activated when the env var CARBON_IMAGE_PATHS is set
// (comma-separated glob allowlist) or CARBON_IMAGE=1 (dev mode).
#[cfg(feature = "image")]
fn maybe_register_image(
    js_ctx: &rquickjs::Context,
    project_dir: &std::path::Path,
) -> anyhow::Result<()> {
    // Read the glob allowlist from env. If unset, image loading is disabled.
    let raw = std::env::var("CARBON_IMAGE_PATHS").unwrap_or_default();
    let enable_all = std::env::var("CARBON_IMAGE").ok().as_deref() == Some("1");

    if raw.is_empty() && !enable_all {
        return Ok(()); // image loading off
    }

    let mut globs: Vec<String> = if raw.is_empty() {
        Vec::new()
    } else {
        raw.split(',').map(|s| s.trim().to_string()).collect()
    };

    if enable_all && globs.is_empty() {
        // Dev mode: allow everything.
        globs.push("**".to_string());
    }

    // Expand ${APP} → project_dir.
    let app_path = project_dir.to_string_lossy().replace('\\', "/");
    let globs: Vec<String> = globs
        .into_iter()
        .map(|g| g.replace("${APP}", &app_path))
        .collect();

    let cache = carbon_image::default_cache();
    js_ctx.with(|ctx| -> anyhow::Result<()> {
        carbon_image::register_image(&ctx, cache, globs)
            .map_err(|e| anyhow::anyhow!("register_image: {e}"))?;
        Ok(())
    })?;

    if std::env::var_os("CARBON_MINI_TIMING").is_some() {
        eprintln!("[carbon-mini] image loading registered");
    }
    Ok(())
}

#[cfg(not(feature = "image"))]
fn maybe_register_image(
    _js_ctx: &rquickjs::Context,
    _project_dir: &std::path::Path,
) -> anyhow::Result<()> {
    // Image feature disabled; no-op.
    Ok(())
}

/// Register Web Audio API globals (DISABLED in Phase 1A to save 0.4 MB).
/// When enabled, only if env var or carbon.toml enables it.
#[cfg(feature = "audio")]
fn maybe_register_audio(
    js_ctx: &rquickjs::Context,
    project_dir: &std::path::Path,
) -> anyhow::Result<()> {
    let audio_from_env = std::env::var_os("CARBON_MINI_AUDIO").is_some();
    let audio_from_toml = std::fs::read_to_string(project_dir.join("carbon.toml"))
        .map(|s| s.contains("audio = true"))
        .unwrap_or(false);

    if !audio_from_env && !audio_from_toml {
        return Ok(());
    }

    js_ctx.with(|ctx| -> anyhow::Result<()> {
        carbon_audio::register_audio(&ctx)
            .map_err(|e| anyhow::anyhow!("register_audio: {e}"))?;
        Ok(())
    })?;

    if std::env::var_os("CARBON_MINI_TIMING").is_some() {
        eprintln!("[carbon-mini] Web Audio API registered");
    }
    Ok(())
}

#[cfg(not(feature = "audio"))]
fn maybe_register_audio(
    _js_ctx: &rquickjs::Context,
    _project_dir: &std::path::Path,
) -> anyhow::Result<()> {
    // Audio feature disabled; no-op.
    Ok(())
}

#[derive(Debug, Clone)]
pub enum UserEvent {
    RequestPaint,
    /// Bundle file changed on disk — re-eval it in the same JS context and
    /// rebuild the scene. Only fired when --dev is passed AND the bundle
    /// file watcher has detected an mtime change.
    ReloadBundle,
    /// A native plugin pushed an event from a worker thread via
    /// `app->push_event(...)`. The main loop forwards it to the JS-side
    /// `__carbon_on_event(name, payloadJson)` dispatcher (installed at
    /// startup, see `install_carbon_event_dispatcher`).
    PluginEvent { name: String, payload: String },
}

/// Build-time helper: compile a JS bundle to QuickJS bytecode, then
/// zstd-compress it. The runtime reads the .qbc.zst file directly,
/// decompresses to memory, deserializes via JS_ReadObject — no parse step.
///
/// Usage: carbon-mini.exe --compile-bundle <input.js> <output.qbc.zst>
fn compile_bundle(input: &str, output: &str) -> Result<()> {
    let src = std::fs::read(input).with_context(|| format!("read {input}"))?;
    let rt = JsRuntime::new().map_err(|e| anyhow!("rt: {e}"))?;
    let ctx = JsContext::builder()
        .with::<intrinsic::Eval>()
        .with::<intrinsic::RegExp>()
        .with::<intrinsic::Json>()
        .with::<intrinsic::MapSet>()
        .with::<intrinsic::TypedArrays>()
        .build(&rt)
        .map_err(|e| anyhow!("ctx: {e}"))?;
    ctx.with(|ctx| -> Result<()> {
        // Compile (don't execute) — JS_Eval with EVAL_TYPE_GLOBAL | EVAL_FLAG_COMPILE_ONLY
        // returns a function value containing the bytecode. We then serialize
        // it via JS_WriteObject. This is the same shape the runtime uses on load.
        use rquickjs::qjs;
        let mut src_with_null = src.clone();
        src_with_null.push(0);
        let cstr_ptr = src_with_null.as_ptr() as *const i8;
        let filename = std::ffi::CString::new(input).unwrap();
        let raw_ctx = ctx.as_raw().as_ptr();
        let func_val = unsafe {
            qjs::JS_Eval(
                raw_ctx,
                cstr_ptr,
                src.len() as u64,
                filename.as_ptr(),
                (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32,
            )
        };
        if unsafe { qjs::JS_IsException(func_val) } {
            return Err(anyhow!("compile failed (JS exception)"));
        }
        let mut out_len: u64 = 0;
        let buf_ptr = unsafe {
            qjs::JS_WriteObject(
                raw_ctx,
                &mut out_len as *mut u64,
                func_val,
                qjs::JS_WRITE_OBJ_BYTECODE as i32,
            )
        };
        if buf_ptr.is_null() {
            return Err(anyhow!("JS_WriteObject returned null"));
        }
        let bytes = unsafe { std::slice::from_raw_parts(buf_ptr, out_len as usize).to_vec() };
        unsafe {
            qjs::js_free(raw_ctx, buf_ptr as *mut std::ffi::c_void);
            qjs::JS_FreeValue(raw_ctx, func_val);
        }
        // lz4-compress the bytecode. Pure-Rust, ~4 GB/s decompress, modest
        // compression ratio (~2× worse than zstd) but adds ~50 KB to the binary
        // vs zstd's ~420 KB. Worth the trade for 36-100 KB bundles.
        // Frame format: 4-byte little-endian uncompressed length prefix +
        // raw lz4 block. Lets the decoder pre-allocate the exact output size.
        let mut compressed = (bytes.len() as u32).to_le_bytes().to_vec();
        compressed.extend_from_slice(&lz4_flex::compress(&bytes));
        std::fs::write(output, &compressed).with_context(|| format!("write {output}"))?;
        eprintln!(
            "[carbon-mini] compiled {} ({} B JS) -> {} ({} B .qbc.zst, {} B bytecode pre-compress)",
            input, src.len(), output, compressed.len(), bytes.len()
        );
        Ok(())
    })?;
    Ok(())
}

/// Read the bundle at `path` and eval it in the given JS context.
/// Used for both initial startup and HMR reloads.
///
/// Three formats supported (same as before):
///   .qbc.zst — lz4-compressed bytecode (default when [runtime] bytecode = true)
///   .qbc     — raw bytecode (rare; if user pre-decompressed)
///   .js      — source, parse-and-eval at runtime
///
/// The .js source path wraps the bundle in an IIFE before eval. This is
/// strictly required for HMR: re-eval'ing top-level `const` / `let`
/// declarations in the same context throws "redeclaration of const X"
/// inside QuickJS. Wrapping in `(function(){ ... })()` makes every
/// declaration local to a fresh function scope, so reloads compose cleanly.
/// Bytecode-compiled scripts already have their own scope per JS_ReadObject
/// payload, so they don't need the wrapper.
fn load_and_eval_bundle(js_ctx: &JsContext, path: &PathBuf) -> Result<()> {
    let raw = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let path_str = path.to_string_lossy();
    let is_zst = path_str.ends_with(".qbc.zst");
    let is_bytecode = is_zst || path_str.ends_with(".qbc");
    let src: Vec<u8> = if is_zst {
        if raw.len() < 4 {
            return Err(anyhow!("bundle .qbc.zst too short ({} B)", raw.len()));
        }
        let uncompressed_len = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        lz4_flex::decompress(&raw[4..], uncompressed_len)
            .map_err(|e| anyhow!("lz4 decompress {}: {e}", path.display()))?
    } else {
        raw
    };

    js_ctx.with(|ctx| -> Result<()> {
        if is_bytecode {
            use rquickjs::qjs;
            let raw_ctx = ctx.as_raw().as_ptr();
            let func_val = unsafe {
                qjs::JS_ReadObject(
                    raw_ctx,
                    src.as_ptr(),
                    src.len() as u64,
                    qjs::JS_READ_OBJ_BYTECODE as i32,
                )
            };
            if unsafe { qjs::JS_IsException(func_val) } {
                return Err(anyhow!("JS_ReadObject failed (bad bytecode)"));
            }
            let result = unsafe { qjs::JS_EvalFunction(raw_ctx, func_val) };
            if unsafe { qjs::JS_IsException(result) } {
                // Read the actual exception so we get a useful error.
                let exc = unsafe { qjs::JS_GetException(raw_ctx) };
                let msg = unsafe {
                    let cstr = qjs::JS_ToCString(raw_ctx, exc);
                    let s = if cstr.is_null() {
                        "<unprintable exception>".to_string()
                    } else {
                        std::ffi::CStr::from_ptr(cstr).to_string_lossy().into_owned()
                    };
                    if !cstr.is_null() {
                        qjs::JS_FreeCString(raw_ctx, cstr);
                    }
                    qjs::JS_FreeValue(raw_ctx, exc);
                    s
                };
                return Err(anyhow!("JS_EvalFunction threw: {msg}"));
            }
            unsafe { qjs::JS_FreeValue(raw_ctx, result) };
        } else {
            // Wrap the source in an IIFE so re-eval doesn't trip over
            // top-level const/let from a previous load.
            let mut wrapped = Vec::with_capacity(src.len() + 32);
            wrapped.extend_from_slice(b"(function(){\n");
            wrapped.extend_from_slice(&src);
            wrapped.extend_from_slice(b"\n})();");
            ctx.eval::<(), _>(wrapped.as_slice())
                .map_err(|e| anyhow!("eval bundle: {e}"))?;
        }
        Ok(())
    })?;
    Ok(())
}

fn main() -> Result<()> {
    prof_zone!("main");
    let t0 = Instant::now();

    prof_zone!("args_resolve");
    let args: Vec<String> = std::env::args().collect();

    // Build-time mode: compile a JS bundle to QuickJS bytecode and exit.
    if args.len() >= 4 && args[1] == "--compile-bundle" {
        return compile_bundle(&args[2], &args[3]);
    }

    // Parse positional project dir + flags. --dev enables in-process HMR:
    // a background thread polls the bundle file's mtime and posts a
    // UserEvent::ReloadBundle when it changes; the event-loop handler
    // re-evals the new bundle in the SAME rquickjs context (so the JS-side
    // __hmr_state Map survives) and rebuilds the scene.
    let mut dev_mode = false;
    let mut positional: Option<PathBuf> = None;
    for a in args.iter().skip(1) {
        if a == "--dev" {
            dev_mode = true;
        } else if !a.starts_with("--") {
            if positional.is_none() {
                positional = Some(PathBuf::from(a));
            }
        }
    }
    let project_dir = positional.unwrap_or_else(|| std::env::current_dir().unwrap());
    let project_dir = project_dir
        .canonicalize()
        .with_context(|| format!("project dir {}", project_dir.display()))?;

    // Locate JS bundle. Prefer zstd-compressed bytecode > raw bytecode > source.
    // The build/CLI emits .qbc.zst when [runtime] bytecode = true in carbon.toml.
    let bundle_candidates = [
        project_dir.join("dist/bundle.qbc.zst"),
        project_dir.join("dist/bundle.qbc"),
        project_dir.join("dist/bundle.js"),
        project_dir.join("counter.js"),
        project_dir.join("bundle.qbc.zst"),
        project_dir.join("bundle.qbc"),
        project_dir.join("bundle.js"),
    ];
    let bundle_path = bundle_candidates.iter().find(|p| p.exists()).cloned();
    timing_log("args_resolved", t0);

    prof_zone!("window_init");
    let event_loop: EventLoop<UserEvent> =
        EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("carbon-mini")
        .with_inner_size(LogicalSize::new(600.0, 400.0))
        .with_resizable(true)
        .with_visible(false)
        .build(&event_loop)
        .context("building window")?;
    let window = Rc::new(window);
    timing_log("window_built", t0);

    // softbuffer context bound to the window
    let context = softbuffer::Context::new(window.clone())
        .map_err(|e| anyhow!("softbuffer ctx: {e}"))?;
    let mut surface = softbuffer::Surface::new(&context, window.clone())
        .map_err(|e| anyhow!("softbuffer surface: {e}"))?;
    timing_log("softbuffer_ready", t0);

    // Scene graph (shared between JS host imports and the paint thread).
    let scene = Arc::new(Mutex::new(Scene::new()));

    // Lazy text engine — only loads font on first text paint.
    let text_engine = Rc::new(RefCell::new(text::TextEngine::new()));
    // Resolve font: prefer user's <project>/assets/font.ttf if present, else the
    // embedded Latin subset baked in at build time.
    text_engine.borrow_mut().try_load_user_font(&project_dir);
    text_engine.borrow_mut().preload();
    timing_log("font_preloaded", t0);

    // Build JS runtime + register host imports.
    let js_rt = JsRuntime::new().map_err(|e| anyhow!("js runtime: {e}"))?;
    // Aggressive GC threshold — we make few transient allocations after init.
    js_rt.set_gc_threshold(64 * 1024);
    js_rt.set_memory_limit(16 * 1024 * 1024);

    // Custom context with only the intrinsics our bundle exercises:
    // - Eval (for the `eval` we invoke from Rust to dispatch click handlers)
    // - RegExp (Solid internals)
    // - Json (JSON.stringify in our renderer's setProperty path)
    // - MapSet (Solid signals + our renderer's Map<id, handler>)
    //
    // Verified empirically: Solid 1.9 + counter.tsx + click events flow
    // end-to-end without Promise/Proxy/Date/TypedArrays/BigInt/etc. The
    // Promise.resolve()/queueMicrotask paths in Solid are gated on
    // Transition.running which we never trigger.
    let js_ctx = JsContext::builder()
        .with::<intrinsic::Eval>()
        .with::<intrinsic::RegExp>()
        .with::<intrinsic::Json>()
        .with::<intrinsic::MapSet>()
        // Phase 1.5δ: enable TypedArrays so the canvas-three-renderer's
        // Float32Array / Uint8Array path works for vertex/index payloads.
        // ~50 KB extra in the binary, but unavoidable for r3f workloads.
        .with::<intrinsic::TypedArrays>()
        // Phase 1.5ε: enable Date/Promise/BigInt/Performance for NPM
        // package compatibility. lodash, date-fns, zod, etc. all assume
        // these built-ins exist at module-init time.
        .with::<intrinsic::Date>()
        .with::<intrinsic::Promise>()
        .with::<intrinsic::BigInt>()
        .with::<intrinsic::Performance>()
        .build(&js_rt)
        .map_err(|e| anyhow!("js ctx: {e}"))?;
    timing_log("js_runtime_ready", t0);

    register_host_imports(&js_ctx, scene.clone(), proxy.clone())?;
    timing_log("host_imports_registered", t0);

    // Plugin loader bootstrap. Order is intentional:
    //   1. Mark THIS thread as the JS thread so `carbon_js_*` host exports
    //      can gate on it.
    //   2. Install the EventLoopProxy into the host_exports global so
    //      `host_push_event` / `host_request_paint` can route from worker
    //      threads.
    //   3. Build a HostCarbonApp pinned for the runtime's lifetime. Plugins
    //      keep `*mut HostCarbonApp` into this; it MUST not move.
    //   4. Install the `__carbon_on_event` JS dispatcher BEFORE registering
    //      plugins, so a register that immediately dispatches an event
    //      doesn't drop it.
    //   5. Load plugins from carbon.toml [plugins] (no-op if missing).
    //   6. Capture the registry; dispatch_register runs after the bundle
    //      eval below so plugins can install globals on top of an already-
    //      live runtime.
    host_exports::mark_current_thread_as_js();
    host_exports::install_event_loop_proxy(proxy.clone());

    let initial_size = window.inner_size();
    // Pull app metadata from carbon.toml if present. This is intentionally
    // best-effort — apps without carbon.toml still get a valid CarbonApp
    // (with empty strings) and the loader simply finds no plugins to load.
    let (cfg_app_name, cfg_app_version) = read_app_metadata(&project_dir);
    let mut host_app = host_exports::HostCarbonAppStorage::new(
        &cfg_app_name,
        &cfg_app_version,
        &project_dir.to_string_lossy(),
        initial_size.width.max(1),
        initial_size.height.max(1),
    );
    // The QuickJS JSContext* serves as the opaque CarbonJSContext*.
    let js_ctx_raw = js_ctx.with(|ctx| ctx.as_raw().as_ptr());
    host_app.set_js_context(js_ctx_raw as *mut host_exports::CarbonJSContext);
    // Wire raw_window_handle / raw_display_handle so GPU plugins (carbon-canvas,
    // future wgpu plugins) can construct a wgpu surface. The fields hold raw
    // OS handles (HWND on Windows, NSView on macOS, X11/Wayland handles on
    // Linux) per the carbon_plugin.h contract. Populated per-platform below;
    // platforms we haven't wired keep the default null pointers.
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        let hwnd = window.hwnd() as *mut std::ffi::c_void;
        // Display handle on Windows is implicitly the desktop; rwh exposes
        // it as an empty marker, so a null pointer is the right value here
        // (consumers know to construct `RawDisplayHandle::Windows(_)` from
        // it without dereferencing).
        host_app.set_raw_window_handles(hwnd, core::ptr::null_mut());
    }

    install_carbon_event_dispatcher(&js_ctx)?;

    let app_ptr = host_app.raw();
    let plugin_entries = read_plugins_section(&project_dir);
    let mut plugin_registry =
        plugin_loader::PluginRegistry::load_from_config(&plugin_entries, &project_dir, app_ptr)
            .unwrap_or_else(|e| {
                eprintln!("[carbon-mini-plugin] registry init failed: {e:#}");
                plugin_loader::PluginRegistry::new(app_ptr)
            });
    timing_log("plugins_loaded", t0);

    maybe_register_image(&js_ctx, &project_dir)?;
    timing_log("image_registered", t0);

    // Web Audio API — opt-in via CARBON_MINI_AUDIO=1 or [runtime] audio = true
    // in carbon.toml. No-op when disabled (zero cold-start cost).
    maybe_register_audio(&js_ctx, &project_dir)?;
    timing_log("audio_registered", t0);

    if let Some(path) = &bundle_path {
        if let Err(e) = load_and_eval_bundle(&js_ctx, path) {
            eprintln!("[carbon-mini] bundle load failed: {e:#}");
            install_hardcoded_scene(&scene);
        }
        timing_log("bundle_evaluated", t0);
    } else {
        install_hardcoded_scene(&scene);
        timing_log("hardcoded_scene_installed", t0);
    }

    // Plugins register AFTER the bundle has run so their installed globals
    // shadow any user defaults; if a plugin needs to run BEFORE the bundle,
    // it can use the `register` hook to set up state and the `after_reload`
    // hook to (re-)install JS globals each time the bundle re-evals.
    plugin_registry.dispatch_register();
    if plugin_registry.plugin_count() > 0 {
        timing_log("plugins_registered", t0);
    }

    // --dev: spawn a background thread that polls the bundle file's mtime
    // and posts UserEvent::ReloadBundle when it changes. We use polling
    // (vs notify) because:
    //   - 100 ms latency is fine for HMR (humans don't notice)
    //   - Zero new transitive deps
    //   - Cross-platform without backend-specific bugs
    //   - Cold-start cost = 0 (thread isn't spawned in non-dev mode)
    // The 50 ms post-change settle delay debounces editor save bursts and
    // also gives the build pipeline (CLI's vite/bun rebuild) time to finish
    // writing the new bytecode atomically.
    if dev_mode {
        if let Some(path) = bundle_path.clone() {
            let proxy_dev = proxy.clone();
            let watch_path_log = path.clone();
            std::thread::spawn(move || {
                // Per-iteration debounce: after detecting a change, wait
                // until the file's mtime+size have stabilized for STABLE_MS
                // before firing. The CLI build pipeline writes the bundle
                // in two steps (bun build → bytecode compile) and Windows
                // sometimes reports multiple mtime ticks during a single
                // logical write. STABLE_MS=80 ms eliminates the bursts while
                // keeping save→reload feel snappy (~180 ms watcher latency).
                const POLL_MS: u64 = 100;
                const STABLE_MS: u64 = 80;
                let initial_meta = std::fs::metadata(&path);
                let mut last_mtime = initial_meta
                    .as_ref()
                    .ok()
                    .and_then(|m| m.modified().ok());
                let mut last_size: u64 = initial_meta.map(|m| m.len()).unwrap_or(0);
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(POLL_MS));
                    let meta = match std::fs::metadata(&path) {
                        Ok(m) => m,
                        Err(_) => continue, // file may be momentarily missing during atomic rename
                    };
                    let cur_mtime = meta.modified().ok();
                    let cur_size = meta.len();
                    if cur_mtime == last_mtime && cur_size == last_size {
                        continue;
                    }
                    // Change detected. Loop until the file stops changing
                    // for STABLE_MS, then fire exactly one ReloadBundle.
                    let mut prev_mtime = cur_mtime;
                    let mut prev_size = cur_size;
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(STABLE_MS));
                        let m2 = match std::fs::metadata(&path) {
                            Ok(m) => m,
                            Err(_) => break,
                        };
                        let m2_mtime = m2.modified().ok();
                        let m2_size = m2.len();
                        if m2_mtime == prev_mtime && m2_size == prev_size {
                            // Stable for STABLE_MS — fire.
                            last_mtime = m2_mtime;
                            last_size = m2_size;
                            let _ = proxy_dev.send_event(UserEvent::ReloadBundle);
                            break;
                        }
                        prev_mtime = m2_mtime;
                        prev_size = m2_size;
                    }
                }
            });
            eprintln!("[carbon-mini] --dev: watching {} for changes", watch_path_log.display());
        }
    }

    // First-paint sequence with two key optimizations on Win32:
    //
    //   1. Skip the pre-show paint. The buffer.present() call below would only
    //      go to a hidden softbuffer surface that the compositor discards on
    //      first show. The redraw handler in the event loop re-paints once the
    //      compositor surface is ready, so the pre-show work is pure waste.
    //
    //   2. Use ShowWindowAsync instead of ShowWindow — the latter blocks the
    //      calling thread for ~80-115ms waiting on the compositor's
    //      surface allocation; the async variant just posts WM_SHOWWINDOW and
    //      returns immediately. We follow it with InvalidateRect so the OS
    //      schedules a WM_PAINT that lands as Event::RedrawRequested.
    {
        timing_log("first_paint_before_show", t0);
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            let hwnd = window.hwnd() as isize;
            extern "system" {
                fn ShowWindowAsync(hwnd: isize, ncmdshow: i32) -> i32;
                fn InvalidateRect(hwnd: isize, rect: *const std::ffi::c_void, erase: i32) -> i32;
            }
            // SW_SHOW = 5
            unsafe {
                ShowWindowAsync(hwnd, 5);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        #[cfg(not(windows))]
        {
            // On non-Windows platforms we keep the original sync paint-then-show
            // dance: the OS compositor on macOS/X11/Wayland may or may not
            // discard the pre-show buffer the same way Win32 does, and the
            // ShowWindowAsync trick is Win32-specific.
            let size = window.inner_size();
            let (w, h) = (size.width.max(1), size.height.max(1));
            if let (Some(nw), Some(nh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) {
                if surface.resize(nw, nh).is_ok() {
                    if let Ok(mut buffer) = surface.buffer_mut() {
                        let mut scene_g = scene.lock().unwrap();
                        scene_g.compute_layout(w as f32, h as f32, &mut text_engine.borrow_mut());
                        if let Some(mut canvas) = paint::Canvas::new(w, h) {
                            canvas.clear_white();
                            paint::paint(
                                &scene_g,
                                &mut canvas.pixmap,
                                &mut buffer,
                                w,
                                h,
                                &mut text_engine.borrow_mut(),
                            );
                            let _ = buffer.present();
                        }
                    }
                }
            }
            window.set_visible(true);
        }
        timing_log("first_paint_visible", t0);
    }

    // Spawn background updater stop-list poller (if updater enabled).
    // Polls manifest server every 24h (or sooner if [updater] config specifies different interval).
    // Non-blocking: runs on a dedicated thread, doesn't block the event loop.
    #[cfg(feature = "updater")]
    {
        std::thread::spawn(|| {
            let check_interval = std::env::var("CARBON_UPDATE_CHECK_INTERVAL")
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(86400); // Default 24h in seconds

            loop {
                std::thread::sleep(std::time::Duration::from_secs(check_interval));

                // Check if updates are available via stop-list polling.
                // In production, this would:
                //   1. Fetch UpdaterManifest from configured URL
                //   2. Verify ed25519 signature with pubkey from carbon.toml [updater]
                //   3. Check if current version is yanked (stop-list)
                //   4. If yanked and auto-rollback enabled, notify app to auto-update
                //   5. If new version available and rollout % allows, notify app
                //
                // For now, this is a placeholder that logs to stderr.
                if let Ok(manifest_url) = std::env::var("CARBON_MANIFEST_URL") {
                    eprintln!("[updater-background] Checking updates from {manifest_url}");
                    // TODO: call carbon_updater::fetch_stop_list() and verify signature
                }
            }
        });
    }

    let mut mouse_pos = (0.0_f32, 0.0_f32);
    // Cloned into the event-loop closure so ReloadBundle can call
    // load_and_eval_bundle without re-entering the borrow checker.
    let reload_path = bundle_path.clone();
    let reload_scene = scene.clone();

    // Move the host_app + registry into the event loop closure. They live
    // for the runtime's full lifetime; only the shutdown handler drops them.
    let mut host_app = host_app;
    let mut plugin_registry = plugin_registry;
    // Caller-owned pixmap: lifted out of `paint::paint` so the main loop
    // can hand the same RGBA8 buffer to plugin `before_paint` hooks (canvas
    // plugins blit GPU readbacks here) before the rasterizer paints UI on
    // top. Reused across frames; only re-allocates on resize.
    let mut paint_canvas: Option<paint::Canvas> = None;

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Run plugin shutdown hooks BEFORE we exit. Bypassed if the
                // OS hard-kills the process, but normal close goes through
                // here so plugins can flush state cleanly.
                plugin_registry.dispatch_on_shutdown();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                let w = size.width.max(1);
                let h = size.height.max(1);
                host_app.set_window_size(w, h);
                plugin_registry.dispatch_on_resize(w, h);
                // Mark scene dirty so the paint loop actually recomputes
                // layout for the new dimensions (otherwise the redraw
                // request is short-circuited by the dirty-flag check).
                {
                    let mut s = scene.lock().unwrap();
                    s.dirty = true;
                }
                window.request_redraw();
            }
            Event::WindowEvent {
                event: WindowEvent::CursorMoved { position, .. },
                ..
            } => {
                mouse_pos = (position.x as f32, position.y as f32);
                if std::env::var_os("CARBON_MINI_CLICK_DEBUG").is_some() {
                    eprintln!("[carbon-mini-move] ({:.1}, {:.1})", position.x, position.y);
                }
            }
            Event::WindowEvent {
                event:
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        button: MouseButton::Left,
                        ..
                    },
                ..
            } => {
                let hit = {
                    let s = scene.lock().unwrap();
                    s.hit_test(mouse_pos.0, mouse_pos.1)
                };
                if std::env::var_os("CARBON_MINI_CLICK_DEBUG").is_some() {
                    eprintln!(
                        "[carbon-mini-click] mouse=({:.1}, {:.1}) hit={:?}",
                        mouse_pos.0, mouse_pos.1, hit
                    );
                }
                if let Some(node_id) = hit {
                    let script = format!(
                        "globalThis.__cm_dispatch_click && globalThis.__cm_dispatch_click({});",
                        node_id
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes())
                            .map_err(|e| anyhow!("dispatch click: {e}"))?;
                        Ok(())
                    });
                }
            }
            Event::UserEvent(UserEvent::RequestPaint) => {
                window.request_redraw();
            }
            Event::UserEvent(UserEvent::PluginEvent { name, payload }) => {
                // Dispatch the event into JS. The dispatcher (installed at
                // startup) routes it to all `globalThis.carbon.on(name, …)`
                // subscribers. We keep this on the JS thread (event loop's
                // closure runs there).
                let escaped_name = json_escape(&name);
                let payload_for_eval = if payload.is_empty() {
                    "null".to_string()
                } else {
                    json_escape(&payload)
                };
                let script = format!(
                    "globalThis.__carbon_on_event && globalThis.__carbon_on_event(\"{escaped_name}\", \"{payload_for_eval}\");"
                );
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    if let Err(e) = ctx.eval::<(), _>(script.as_bytes()) {
                        eprintln!("[carbon-mini-plugin] dispatch `{name}` failed: {e}");
                    }
                    Ok(())
                });
            }
            Event::UserEvent(UserEvent::ReloadBundle) => {
                let t_reload = Instant::now();
                if let Some(path) = &reload_path {
                    // 0. Notify plugins that an HMR reload is about to start
                    //    so they can pause workers and drop JS-owned values.
                    plugin_registry.dispatch_before_reload();

                    // 1. Tell the JS side to harvest signals + drop its
                    //    renderer state. The user's bundle exports a
                    //    __cm_hmr_reset hook on globalThis the first time
                    //    it loads (see packages/mini-runtime/src/index.ts);
                    //    this clears rootNode, click handlers, nextId etc.
                    //    so the next mount() builds a fresh tree.
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(
                            "globalThis.__cm_hmr_reset && globalThis.__cm_hmr_reset();"
                                .as_bytes(),
                        )
                        .ok();
                        Ok(())
                    });

                    // 2. Reset the Rust-side scene graph: drop every node
                    //    and the Taffy tree. The next bundle's mount() call
                    //    will recreate root + children with fresh IDs.
                    {
                        let mut s = reload_scene.lock().unwrap();
                        s.reset_for_hmr();
                    }

                    // 3. Re-eval the bundle in the SAME context. The
                    //    __hmr_state Map on globalThis survives because
                    //    we don't drop the runtime — createPersistentSignal
                    //    reads its previous values back during construction.
                    match load_and_eval_bundle(&js_ctx, path) {
                        Ok(()) => {
                            let ms = t_reload.elapsed().as_secs_f64() * 1000.0;
                            eprintln!("[carbon-mini-hmr] reloaded in {ms:.1} ms");
                        }
                        Err(e) => {
                            eprintln!("[carbon-mini-hmr] reload FAILED: {e:#}");
                        }
                    }

                    // 4. Plugins re-install whatever globals the bundle's
                    //    re-eval clobbered. We do NOT call register again;
                    //    plugins manage their own re-init via after_reload.
                    plugin_registry.dispatch_after_reload();

                    // 5. Repaint with the new tree.
                    window.request_redraw();
                }
            }
            Event::RedrawRequested(_) => {
                prof_zone!("frame_redraw_event");

                // Drain any pending requestAnimationFrame callbacks before
                // we paint. They may issue draw commands that change the
                // wgpu surface contents; we want those committed *before*
                // the readback path picks them up below.
                let drained = js_ctx.with(|ctx| -> bool {
                    let now_ms = (Instant::now().elapsed().as_secs_f64() * 1000.0) as f64;
                    let script = format!(
                        "globalThis.__cm_drain_raf && globalThis.__cm_drain_raf({});",
                        now_ms
                    );
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    // Whether anything was drained — if so, request another paint
                    // so the rAF loop continues.
                    let q_size: i64 = ctx
                        .eval::<i64, _>(
                            "globalThis.__cm_raf_queue ? globalThis.__cm_raf_queue.size : 0".as_bytes(),
                        )
                        .unwrap_or(0);
                    q_size > 0
                });

                // ─── Damage Tracking ───────────────────────────────────────────
                // Window-level dirty tracking: skip entire paint if scene unchanged
                // since last frame. This is the biggest battery win for idle UIs.
                let scene_dirty = {
                    let s = scene.lock().unwrap();
                    s.dirty
                };

                if !scene_dirty && !drained {
                    // Nothing changed and no rAF callbacks — skip entire paint pass.
                    // This collapses idle frame from ~5ms of work to ~0ms (20-40% battery win).
                    return;
                }

                let size = window.inner_size();
                let (w, h) = (size.width.max(1), size.height.max(1));
                if let (Some(nw), Some(nh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) {
                    if let Err(_e) = surface.resize(nw, nh) {
                        return;
                    }
                    // Lazy-allocate / resize the caller-owned pixmap.
                    let canvas_ok = match &mut paint_canvas {
                        Some(c) => c.ensure_size(w, h),
                        None => {
                            paint_canvas = paint::Canvas::new(w, h);
                            paint_canvas.is_some()
                        }
                    };
                    if !canvas_ok { return; }
                    let canvas = paint_canvas.as_mut().unwrap();
                    if let Ok(mut buffer) = surface.buffer_mut() {
                        {
                            prof_zone!("frame_layout");
                            let mut scene_g = scene.lock().unwrap();
                            scene_g.compute_layout(w as f32, h as f32, &mut text_engine.borrow_mut());
                        }
                        // Reset to opaque white before plugins / rasterizer
                        // composite into the pixmap.
                        canvas.clear_white();
                        // before_paint now hands plugins a real RGBA8 buffer
                        // they can blit into. Canvas plugins read their
                        // wgpu offscreen render target and blit to their
                        // layout box; FPS / telemetry plugins just observe.
                        let stride = canvas.stride_bytes();
                        plugin_registry.dispatch_before_paint(
                            canvas.as_bytes_mut(),
                            w,
                            h,
                            stride,
                        );
                        paint::paint(
                            &scene.lock().unwrap(),
                            &mut canvas.pixmap,
                            &mut buffer,
                            w,
                            h,
                            &mut text_engine.borrow_mut(),
                        );

                        // Clear dirty flag after successful paint.
                        // Next RedrawRequested will skip paint if nothing changed.
                        {
                            let mut scene_g = scene.lock().unwrap();
                            scene_g.dirty = false;
                        }

                        // Mark first frame success for updater crash-counter reset.
                        // Only fires once per session — subsequent paints don't re-execute.
                        #[cfg(feature = "updater")]
                        {
                            static FIRST_FRAME_MARKED: std::sync::atomic::AtomicBool =
                                std::sync::atomic::AtomicBool::new(false);
                            if !FIRST_FRAME_MARKED.swap(true, std::sync::atomic::Ordering::SeqCst) {
                                if let Ok(install_dir) = std::env::var("CARBON_INSTALL_DIR") {
                                    let _ = carbon_updater::SlotState::load(std::path::Path::new(&install_dir))
                                        .and_then(|mut state| {
                                            state.mark_first_frame(std::path::Path::new(&install_dir))
                                        })
                                        .map_err(|e| eprintln!("[updater] first-frame mark failed: {e}"));
                                }
                            }
                        }

                        let _ = buffer.present();
                        plugin_registry.dispatch_after_paint();
                    }
                }

                // Schedule the next frame if rAF callbacks scheduled new ones
                // (which is the typical pattern: a callback re-arms itself).
                if drained {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    });
}

mod paint {
    #[cfg(feature = "gpu")]
    use super::gpu;
    use super::scene::{NodeKind, Scene};
    use super::text::TextEngine;
    use std::time::Instant;
    pub use tiny_skia::Pixmap;
    use tiny_skia::{Color, FillRule, Paint, PathBuilder, Rect, Transform};

    /// Emit fine-grained sub-step timings inside paint when env var set.
    /// Same env gate as outer timing_log.
    fn psub(label: &str, t: Instant) {
        if std::env::var_os("CARBON_MINI_TIMING").is_some() {
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            eprintln!("[carbon-mini-timing] phase=paint_{label} elapsed_ms={ms:.2}");
        }
    }

    /// Caller-owned, frame-reusable pixmap. Lifted out of `paint::paint` so
    /// the main loop can hand the same RGBA8 buffer to the plugin
    /// `before_paint` hook (canvas plugins blit GPU readbacks here) before
    /// the rasterizer paints UI on top.
    ///
    /// Re-allocates only when the window size changes.
    pub struct Canvas {
        pub pixmap: Pixmap,
    }

    impl Canvas {
        pub fn new(w: u32, h: u32) -> Option<Self> {
            Some(Self { pixmap: Pixmap::new(w.max(1), h.max(1))? })
        }

        /// Resize if dimensions changed; otherwise reuse the existing
        /// allocation.
        pub fn ensure_size(&mut self, w: u32, h: u32) -> bool {
            let w = w.max(1);
            let h = h.max(1);
            if self.pixmap.width() == w && self.pixmap.height() == h {
                return true;
            }
            match Pixmap::new(w, h) {
                Some(p) => { self.pixmap = p; true }
                None => false,
            }
        }

        pub fn width(&self) -> u32 { self.pixmap.width() }
        pub fn height(&self) -> u32 { self.pixmap.height() }
        pub fn stride_bytes(&self) -> u32 { self.pixmap.width() * 4 }

        /// Mutable view over the raw RGBA8 (premultiplied) bytes. Format
        /// matches what `carbon_plugin_before_paint` expects.
        pub fn as_bytes_mut(&mut self) -> &mut [u8] {
            self.pixmap.data_mut()
        }

        /// Reset the pixmap to opaque white at the start of each frame.
        pub fn clear_white(&mut self) {
            self.pixmap.fill(Color::from_rgba8(255, 255, 255, 255));
        }
    }

    /// Paint the scene into the caller-owned `pixmap`, then convert to the
    /// softbuffer XRGB layout in `buffer`.
    ///
    /// The caller owns the Pixmap so it can be handed to plugin
    /// `before_paint` hooks (which write GPU readbacks into it) before this
    /// rasterizes UI on top. After this returns, the pixmap holds the final
    /// composited frame in RGBA8 premultiplied; we then convert to XRGB.
    pub fn paint(
        scene: &Scene,
        pixmap: &mut Pixmap,
        buffer: &mut [u32],
        w: u32,
        h: u32,
        text_engine: &mut TextEngine,
    ) {
        prof_zone!("frame_paint");
        let pt0 = Instant::now();
        psub("pixmap_provided", pt0);

        {
            prof_zone!("paint_nodes");
            paint_node(scene, scene.root, 0.0, 0.0, pixmap, text_engine);
        }
        psub("nodes_painted", pt0);

        // Convert RGBA premultiplied -> 0x00RRGGBB.
        {
            prof_zone!("rgba_convert");
            let pixels = pixmap.data();
            let n = (w as usize) * (h as usize);
            for i in 0..n {
                let r = pixels[i * 4] as u32;
                let g = pixels[i * 4 + 1] as u32;
                let b = pixels[i * 4 + 2] as u32;
                buffer[i] = (r << 16) | (g << 8) | b;
            }
        }
        psub("rgba_converted", pt0);
    }

    fn paint_node(
        scene: &Scene,
        id: u32,
        parent_x: f32,
        parent_y: f32,
        pixmap: &mut Pixmap,
        text_engine: &mut TextEngine,
    ) {
        let node = match scene.nodes.get(&id) {
            Some(n) => n,
            None => return,
        };
        let layout = match node.computed_layout {
            Some(l) => l,
            None => return,
        };
        let x = parent_x + layout.location.x;
        let y = parent_y + layout.location.y;
        let w = layout.size.width;
        let h = layout.size.height;

        // Background
        if let Some(bg) = node.props.background {
            let a = ((bg >> 24) & 0xFF) as u8;
            let r = ((bg >> 16) & 0xFF) as u8;
            let g = ((bg >> 8) & 0xFF) as u8;
            let b = (bg & 0xFF) as u8;
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, a);
            paint.anti_alias = true;

            if node.props.border_radius > 0.0 {
                let rr = node.props.border_radius;
                if let Some(path) = rounded_rect_path(x, y, w, h, rr) {
                    pixmap.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            } else if let Some(rect) = Rect::from_xywh(x, y, w.max(0.001), h.max(0.001)) {
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }

        // Text
        if let NodeKind::Text = node.kind {
            if let Some(text) = &node.props.text {
                let color_argb = node.props.color.unwrap_or(0xFF_000000);
                let font_size = node.props.font_size.unwrap_or(14.0);
                text_engine.draw_text(pixmap, text, x, y, font_size, color_argb);
            }
        }

        // GPU canvas: read back from the offscreen wgpu texture and
        // blit into the pixmap at our layout box. Skipped if the node
        // never registered a canvas_id (lazy <canvas> not yet mounted).
        // DISABLED: Phase 1A removes GPU feature to eliminate 2.5 MB wgpu dependency.
        #[cfg(feature = "gpu")]
        if let NodeKind::Canvas = node.kind {
            if let Some(canvas_id) = node.props.canvas_id {
                let pt_canvas = Instant::now();
                if let Some((cw, ch, rgba)) = gpu::read_surface_pixels(canvas_id) {
                    blit_rgba(pixmap, &rgba, cw, ch, x, y, w, h);
                    if std::env::var_os("CARBON_MINI_TIMING").is_some() {
                        let ms = pt_canvas.elapsed().as_secs_f64() * 1000.0;
                        eprintln!(
                            "[carbon-mini-timing] phase=canvas_blit id={canvas_id} elapsed_ms={ms:.2}"
                        );
                    }
                }
            }
        }

        for &cid in &node.children {
            paint_node(scene, cid, x, y, pixmap, text_engine);
        }
    }

    /// Blit RGBA8 pixels from a GPU readback into a tiny-skia pixmap at
    /// `(dst_x, dst_y)` with size `(dst_w, dst_h)`. Currently 1:1 — if
    /// the canvas's GPU resolution doesn't match the layout box, we
    /// clip rather than scale (Phase 2 will likely upgrade this to
    /// nearest/bilinear sampling on the CPU side, but for now matching
    /// width/height is the simplest correct path).
    ///
    /// tiny-skia uses RGBA premultiplied; wgpu hands us straight RGBA.
    /// For Phase 1 we accept that non-opaque canvas pixels won't blend
    /// perfectly through the existing path. Most canvases are opaque
    /// (clear with alpha=1.0), so this is fine for the demo.
    fn blit_rgba(
        pixmap: &mut Pixmap,
        src: &[u8],
        src_w: u32,
        src_h: u32,
        dst_x: f32,
        dst_y: f32,
        dst_w: f32,
        dst_h: f32,
    ) {
        let pw = pixmap.width();
        let ph = pixmap.height();
        let dx = dst_x.round().max(0.0) as u32;
        let dy = dst_y.round().max(0.0) as u32;
        // Clip blit width/height to whichever is smaller of (canvas
        // texture size, layout box size, framebuffer remaining).
        let blit_w = (src_w.min(dst_w.round().max(0.0) as u32))
            .min(pw.saturating_sub(dx));
        let blit_h = (src_h.min(dst_h.round().max(0.0) as u32))
            .min(ph.saturating_sub(dy));
        if blit_w == 0 || blit_h == 0 {
            return;
        }
        let dst = pixmap.pixels_mut();
        for row in 0..blit_h {
            let src_off = (row as usize) * (src_w as usize) * 4;
            let src_row = &src[src_off..src_off + (blit_w as usize) * 4];
            for col in 0..blit_w {
                let s = (col as usize) * 4;
                let r = src_row[s];
                let g = src_row[s + 1];
                let b = src_row[s + 2];
                let a = src_row[s + 3];
                // tiny-skia stores premultiplied RGBA. wgpu hands us
                // straight (non-premultiplied) RGBA. Premultiply here.
                let r_p = ((r as u16 * a as u16 + 127) / 255) as u8;
                let g_p = ((g as u16 * a as u16 + 127) / 255) as u8;
                let b_p = ((b as u16 * a as u16 + 127) / 255) as u8;
                let pixel = tiny_skia::PremultipliedColorU8::from_rgba(r_p, g_p, b_p, a)
                    .unwrap_or_else(|| {
                        tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 255).unwrap()
                    });
                let dst_idx = (dy + row) as usize * pw as usize + (dx + col) as usize;
                if dst_idx < dst.len() {
                    dst[dst_idx] = pixel;
                }
            }
        }
    }

    fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.quad_to(x + w, y, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.quad_to(x + w, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.quad_to(x, y + h, x, y + h - r);
        pb.line_to(x, y + r);
        pb.quad_to(x, y, x + r, y);
        pb.close();
        pb.finish()
    }
}

fn install_hardcoded_scene(scene: &Arc<Mutex<Scene>>) {
    let mut s = scene.lock().unwrap();
    s.create_node(
        1,
        "view",
        PaintProps {
            background: Some(0xFFE5_E7EB),
            ..PaintProps::default()
        },
    );
    s.set_root(1);
    s.create_node(
        2,
        "text",
        PaintProps {
            text: Some("carbon-mini v2 hardcoded scene (no JS)".to_string()),
            font_size: Some(20.0),
            color: Some(0xFF11_1827),
            ..PaintProps::default()
        },
    );
    s.insert_node(1, 2, None);
    s.create_node(
        3,
        "view",
        PaintProps {
            background: Some(0xFF3B_82F6),
            border_radius: 6.0,
            ..PaintProps::default()
        },
    );
    s.insert_node(1, 3, None);
    s.create_node(
        4,
        "text",
        PaintProps {
            text: Some("Click me".to_string()),
            color: Some(0xFFFF_FFFF),
            font_size: Some(16.0),
            ..PaintProps::default()
        },
    );
    s.insert_node(3, 4, None);
    s.dirty = true;
}

fn register_host_imports(
    js_ctx: &JsContext,
    scene: Arc<Mutex<Scene>>,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let global = ctx.globals();

        // console.log — emits to stderr when CARBON_MINI_TIMING=1, no-op otherwise.
        // Phase 1.5δ kept this routed through stderr so debug breadcrumbs can
        // surface during the GPU integration smoke test without changing the
        // public API. Apps that always-log via console.log still pay zero in
        // production runs. Accepts any rquickjs Value (number/object/etc.)
        // and best-effort stringifies it so we don't throw on `console.log(x, y)`.
        let console_log = Function::new(ctx.clone(), |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
            if std::env::var_os("CARBON_MINI_TIMING").is_some() {
                let mut buf = String::new();
                for (i, a) in args.0.iter().enumerate() {
                    if i > 0 { buf.push(' '); }
                    if let Some(s) = a.as_string() {
                        if let Ok(s) = s.to_string() { buf.push_str(&s); continue; }
                    }
                    if let Some(n) = a.as_number() {
                        buf.push_str(&n.to_string()); continue;
                    }
                    if let Some(b) = a.as_bool() { buf.push_str(&b.to_string()); continue; }
                    if a.is_null() { buf.push_str("null"); continue; }
                    if a.is_undefined() { buf.push_str("undefined"); continue; }
                    buf.push_str("[object]");
                }
                eprintln!("[carbon-mini-js] {buf}");
            }
        })
            .map_err(|e| anyhow!("console.log: {e}"))?;
        let console = rquickjs::Object::new(ctx.clone()).map_err(|e| anyhow!("console: {e}"))?;
        console
            .set("log", console_log)
            .map_err(|e| anyhow!("console set: {e}"))?;
        global
            .set("console", console)
            .map_err(|e| anyhow!("set console: {e}"))?;

        // __cm_create_node(id, tag, propsJson)
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64, tag: String, props_json: String| -> Result<(), rquickjs::Error> {
                    let props: PaintProps = serde_json::from_str(&props_json).unwrap_or_default();
                    let mut s = scene.lock().unwrap();
                    s.create_node(id as u32, &tag, props);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("create_node: {e}"))?;
            global
                .set("__cm_create_node", f)
                .map_err(|e| anyhow!("set __cm_create_node: {e}"))?;
        }

        // __cm_set_text(id, text)
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64, text: String| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.set_text(id as u32, text);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("set_text: {e}"))?;
            global
                .set("__cm_set_text", f)
                .map_err(|e| anyhow!("set __cm_set_text: {e}"))?;
        }

        // __cm_set_prop(id, key, valueJson)
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64,
                      key: String,
                      value_json: String|
                      -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.set_prop(id as u32, &key, &value_json);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("set_prop: {e}"))?;
            global
                .set("__cm_set_prop", f)
                .map_err(|e| anyhow!("set __cm_set_prop: {e}"))?;
        }

        // __cm_insert_node(parentId, childId, beforeId)
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |parent: i64, child: i64, before: i64| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    let before_opt = if before < 0 { None } else { Some(before as u32) };
                    s.insert_node(parent as u32, child as u32, before_opt);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("insert_node: {e}"))?;
            global
                .set("__cm_insert_node", f)
                .map_err(|e| anyhow!("set __cm_insert_node: {e}"))?;
        }

        // __cm_remove_node(id)
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.remove_node(id as u32);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("remove_node: {e}"))?;
            global
                .set("__cm_remove_node", f)
                .map_err(|e| anyhow!("set __cm_remove_node: {e}"))?;
        }

        // __cm_set_root(id)
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.set_root(id as u32);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("set_root: {e}"))?;
            global
                .set("__cm_set_root", f)
                .map_err(|e| anyhow!("set __cm_set_root: {e}"))?;
        }

        // __cm_request_paint()
        {
            let proxy = proxy.clone();
            let f = Function::new(ctx.clone(), move || -> Result<(), rquickjs::Error> {
                let _ = proxy.send_event(UserEvent::RequestPaint);
                Ok(())
            })
            .map_err(|e| anyhow!("request_paint: {e}"))?;
            global
                .set("__cm_request_paint", f)
                .map_err(|e| anyhow!("set __cm_request_paint: {e}"))?;
        }

        // ─── GPU canvas host imports (Phase 1 — OPTIONAL via 'gpu' feature) ───────
        // Phase 1A disables GPU feature to eliminate 2.5 MB wgpu dependency.
        // Phase 2: migrates to carbon-canvas plugin with dynamic loading.
        #[cfg(feature = "gpu")]
        {
            // Lazy: the GPU device is only created on the FIRST __carbon_canvas_create
            // call. UI-only apps that never instantiate a <canvas> never trigger
            // wgpu init, so cold-start is unchanged. See gpu.rs.

            // __carbon_canvas_create(width, height) -> id
            {
                let f = Function::new(
                    ctx.clone(),
                    move |w: i64, h: i64| -> Result<i64, rquickjs::Error> {
                        match gpu::create_surface(w.max(1) as u32, h.max(1) as u32) {
                            Ok(id) => Ok(id as i64),
                            Err(e) => {
                                eprintln!("[carbon-mini] canvas create failed: {e:#}");
                                Ok(0) // 0 = invalid id; JS-side checks for this
                            }
                        }
                    },
                )
                .map_err(|e| anyhow!("canvas_create: {e}"))?;
                global
                    .set("__carbon_canvas_create", f)
                    .map_err(|e| anyhow!("set __carbon_canvas_create: {e}"))?;
            }

            // __carbon_canvas_resize(id, width, height)
            {
                let f = Function::new(
                    ctx.clone(),
                    move |id: i64, w: i64, h: i64| -> Result<(), rquickjs::Error> {
                        let _ = gpu::resize_surface(id as u32, w.max(1) as u32, h.max(1) as u32);
                        Ok(())
                    },
                )
                .map_err(|e| anyhow!("canvas_resize: {e}"))?;
                global
                    .set("__carbon_canvas_resize", f)
                    .map_err(|e| anyhow!("set __canvas_resize: {e}"))?;
            }

            // __carbon_canvas_clear(id, r, g, b, a)
            {
                let proxy = proxy.clone();
                let f = Function::new(
                    ctx.clone(),
                    move |id: i64, r: f64, g: f64, b: f64, a: f64| -> Result<(), rquickjs::Error> {
                        let _ = gpu::clear_surface(id as u32, r as f32, g as f32, b as f32, a as f32);
                        let _ = proxy.send_event(UserEvent::RequestPaint);
                        Ok(())
                    },
                )
                .map_err(|e| anyhow!("canvas_clear: {e}"))?;
                global
                    .set("__carbon_canvas_clear", f)
                    .map_err(|e| anyhow!("set __carbon_canvas_clear: {e}"))?;
            }

            // __carbon_canvas_destroy(id)
            {
                let f = Function::new(
                    ctx.clone(),
                    move |id: i64| -> Result<(), rquickjs::Error> {
                        gpu::destroy_surface(id as u32);
                        Ok(())
                    },
                )
                .map_err(|e| anyhow!("canvas_destroy: {e}"))?;
                global
                    .set("__carbon_canvas_destroy", f)
                    .map_err(|e| anyhow!("set __carbon_canvas_destroy: {e}"))?;
            }

            // __carbon_canvas_execute_commands(id, jsonString) — Phase 1.5δ entry
            // point. Parses the command list and runs it against the surface's
            // executor (lazy-init on first call). Errors are logged in Rust;
            // we return silently so a malformed command never crashes JS.
            {
                let proxy = proxy.clone();
                let f = Function::new(
                    ctx.clone(),
                    move |id: i64, json: String| -> Result<(), rquickjs::Error> {
                        gpu::execute_commands_json(id as u32, &json);
                        let _ = proxy.send_event(UserEvent::RequestPaint);
                        Ok(())
                    },
                )
                .map_err(|e| anyhow!("canvas_execute_commands: {e}"))?;
                global
                    .set("__carbon_canvas_execute_commands", f)
                    .map_err(|e| anyhow!("set __carbon_canvas_execute_commands: {e}"))?;
            }
        }

        // ─── requestAnimationFrame / cancelAnimationFrame ────────────────
        //
        // We don't have a DOM. The model: each rAF call appends the JS
        // callback to a queue and posts a RequestPaint user event. On the
        // next Event::RedrawRequested, the event-loop drains the queue,
        // invokes each callback with the current timestamp, then performs
        // the paint. cancelAnimationFrame walks the queue and removes by
        // handle.
        //
        // The queue is stored on the JS side as a Map<handle, Function> on
        // globalThis (because rquickjs Function values can't be moved
        // through Rust-side state easily). Rust orchestrates by calling
        // `__cm_drain_raf` from the redraw handler.
        {
            // Initialize the JS-side support: a Map of pending rAF
            // callbacks, a counter for handles, and a drain helper that
            // the redraw path invokes once per frame.
            ctx.eval::<(), _>(
                br#"
                (function(){
                  if (globalThis.__cm_raf_queue) return;
                  const queue = new Map();
                  let nextHandle = 1;
                  globalThis.requestAnimationFrame = function(cb) {
                    if (typeof cb !== 'function') return 0;
                    const h = nextHandle++;
                    queue.set(h, cb);
                    if (typeof __cm_request_paint === 'function') __cm_request_paint();
                    return h;
                  };
                  globalThis.cancelAnimationFrame = function(h) {
                    queue.delete(h);
                  };
                  globalThis.__cm_raf_queue = queue;
                  globalThis.__cm_drain_raf = function(now) {
                    if (queue.size === 0) return false;
                    // Snapshot + clear so callbacks scheduling new rAFs don't recurse.
                    const cbs = Array.from(queue.values());
                    queue.clear();
                    for (let i = 0; i < cbs.length; i++) {
                      try { cbs[i](now); } catch (e) {}
                    }
                    return true;
                  };
                })();
                "#.as_slice(),
            )
            .ok();
        }

        // ─── Phase 3: register fast-math classes (lazy, opt-in) ──────────
        // Bundles call `globalThis.__cm_register_math()` during init to
        // install Vector3/Matrix4/Quaternion/Box3/Frustum/Color globals.
        // The carbon-fast-import Vite plugin emits this call automatically
        // when it detects rewritten three.js imports. UI-only apps don't
        // need to call it — keeping the prototype allocations off the
        // cold path entirely.
        {
            let f = Function::new(
                ctx.clone(),
                move |ctx: rquickjs::Ctx<'_>| -> Result<(), rquickjs::Error> {
                    carbon_fast_math::register_math(&ctx)
                        .map_err(|_| rquickjs::Error::Exception)
                },
            )
            .map_err(|e| anyhow!("register_math: {e}"))?;
            global
                .set("__cm_register_math", f)
                .map_err(|e| anyhow!("set __cm_register_math: {e}"))?;
        }

        Ok(())
    })?;
    Ok(())
}

// ─── Plugin loader plumbing ────────────────────────────────────────────────

/// Read just the [app] section from carbon.toml — name + version. Best-effort:
/// returns ("", "") if the file is missing or unparseable, matching the
/// runtime's "no carbon.toml is fine" stance.
fn read_app_metadata(project_dir: &PathBuf) -> (String, String) {
    let path = project_dir.join("carbon.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return (String::new(), String::new()),
    };
    // We intentionally avoid pulling in carbon-core's full Config here —
    // older carbon.toml files in the test fixtures sometimes lack
    // [app.window] which carbon-core requires. A minimal local schema with
    // only the fields we need is more forgiving.
    #[derive(serde::Deserialize, Default)]
    struct LocalApp {
        #[serde(default)]
        name: String,
        #[serde(default)]
        version: String,
    }
    #[derive(serde::Deserialize, Default)]
    struct LocalCfg {
        #[serde(default)]
        app: LocalApp,
    }
    let cfg: LocalCfg = toml::from_str(&text).unwrap_or_default();
    (cfg.app.name, cfg.app.version)
}

/// Read [plugins] from carbon.toml. Returns an empty map if carbon.toml is
/// missing, has no [plugins] section, or fails to parse the section. The
/// loader treats an empty map as a no-op.
fn read_plugins_section(
    project_dir: &PathBuf,
) -> std::collections::BTreeMap<String, carbon_core::config::PluginEntry> {
    let path = project_dir.join("carbon.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return Default::default(),
    };
    // Local schema mirroring core::config::PluginsSection — gives us a
    // non-strict parse that ignores all the other top-level sections.
    #[derive(serde::Deserialize, Default)]
    struct LocalCfg {
        #[serde(default)]
        plugins: std::collections::BTreeMap<String, carbon_core::config::PluginEntry>,
    }
    match toml::from_str::<LocalCfg>(&text) {
        Ok(c) => c.plugins,
        Err(e) => {
            // A parse error in [plugins] is worth surfacing — silently
            // skipping would hide typos.
            eprintln!(
                "[carbon-mini-plugin] WARNING: failed to parse [plugins] in {}: {e}",
                path.display()
            );
            Default::default()
        }
    }
}

/// Install the JS-side `__carbon_on_event` dispatcher and the `carbon.on`
/// subscription API. Plugins push events from worker threads via
/// `app->push_event(name, payload)`; our event-loop handler forwards them
/// here as `__carbon_on_event(name, payloadJson)` calls.
fn install_carbon_event_dispatcher(js_ctx: &JsContext) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(
            br#"
            (function(){
              if (globalThis.__carbon_on_event) return;
              const handlers = new Map(); // name -> Set<fn>
              globalThis.carbon = globalThis.carbon || {};
              globalThis.carbon.on = function(name, fn) {
                if (typeof name !== 'string' || typeof fn !== 'function') {
                  throw new TypeError('carbon.on(name, fn): name must be string, fn must be function');
                }
                let set = handlers.get(name);
                if (!set) { set = new Set(); handlers.set(name, set); }
                set.add(fn);
                return function unsubscribe() { handlers.get(name)?.delete(fn); };
              };
              globalThis.__carbon_on_event = function(name, payloadJson) {
                const set = handlers.get(name);
                if (!set || set.size === 0) return;
                let payload = null;
                try { payload = (payloadJson === '' || payloadJson == null) ? null : JSON.parse(payloadJson); }
                catch (e) { /* keep payload null */ }
                // Snapshot to allow handlers to unsubscribe during dispatch.
                for (const h of Array.from(set)) {
                  try { h(payload, name); } catch (e) {
                    if (typeof console !== 'undefined' && console.error) console.error(e);
                  }
                }
              };
            })();
            "#.as_slice(),
        ).map_err(|e| anyhow!("install __carbon_on_event: {e}"))?;
        Ok(())
    })?;
    Ok(())
}

/// Minimal JSON-string escape for embedding a UTF-8 string into a JS source
/// snippet wrapped in double quotes. We use this to build the call site for
/// `__carbon_on_event(name, payloadJson)` from a plugin event.
///
/// We reach for hand-rolled escape rather than `serde_json::to_string` so
/// the surrounding quotes are added by the caller — keeps the call sites
/// readable at the string-literal level.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}
