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

// Last known window dimensions, kept in JS-thread-reachable storage so
// the __cm_layout_box host import can compute a fresh layout against
// the current viewport without waiting for the next paint. Updated on
// every WindowEvent::Resized.
static HOST_WINDOW_SIZE: Mutex<(f32, f32)> = Mutex::new((1280.0, 800.0));
use std::time::Instant;
use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, MouseButton, WindowEvent};
use tiny_skia::{Paint, Rect, Transform};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder};
use tao::keyboard::{Key, ModifiersState};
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

/// Drain QuickJS's pending-job queue (Promise resolutions, queueMicrotask
/// callbacks, etc.) AND force-flush React's pending Concurrent-mode work.
/// Must be called after every operation that touches the JS context;
/// without it async chains never advance — React's passive effects never
/// fire, fetch().then() callbacks never run, and the app freezes at its
/// initial render. Loops with a generous safety cap so a runaway promise
/// chain still returns control to the event loop.
fn drain_js_jobs(rt: &rquickjs::Runtime) {
    let mut iters = 0usize;
    while iters < 10_000 {
        match rt.execute_pending_job() {
            Ok(true) => { iters += 1; }
            Ok(false) => break,
            Err(e) => {
                eprintln!("[carbon-mini] pending job error: {e:?}");
                return;
            }
        }
    }
    if iters >= 10_000 {
        eprintln!("[carbon-mini] drain_js_jobs hit 10k iteration cap");
    }
}

/// Force-flush any React Concurrent-mode work queued up by setState()
/// calls inside Promise .then handlers / async/await continuations.
/// ConcurrentRoot batches those updates until the next "natural event
/// boundary"; carbon-mini doesn't have one, so we synthesize one here.
/// Pump pending microtasks both before and after so any setState that
/// fires inside the flush gets drained too.
fn drain_and_flush_react(rt: &rquickjs::Runtime, js_ctx: &rquickjs::Context) {
    drain_js_jobs(rt);
    let _ = js_ctx.with(|ctx| -> rquickjs::Result<()> {
        ctx.eval::<(), _>(b"globalThis.__cm_flush_react && globalThis.__cm_flush_react();".as_slice())?;
        Ok(())
    });
    drain_js_jobs(rt);
}

mod scene;
mod css_parse;
mod blur;
mod async_image;
mod os_theme;
use scene::{PaintProps, Scene};

mod text;
mod svg;

/// Walk from root to find a node and return its accumulated x offset
/// (useful for hit-test math where we have a screen coordinate and need
/// it in box-local space). Scene doesn't track parent ids, so we walk
/// down. Returns 0.0 if the node has no computed layout yet.
fn absolute_x(s: &Scene, target: u32) -> f32 {
    fn walk(s: &Scene, id: u32, target: u32, acc: f32) -> Option<f32> {
        let n = s.nodes.get(&id)?;
        let layout = n.computed_layout?;
        let x = acc + layout.location.x;
        if id == target {
            return Some(x);
        }
        for &c in &n.children {
            if let Some(found) = walk(s, c, target, x) {
                return Some(found);
            }
        }
        None
    }
    walk(s, s.root, target, 0.0).unwrap_or(0.0)
}

/// Companion to [`absolute_x`] for the y axis.
fn absolute_y(s: &Scene, target: u32) -> f32 {
    fn walk(s: &Scene, id: u32, target: u32, acc: f32) -> Option<f32> {
        let n = s.nodes.get(&id)?;
        let layout = n.computed_layout?;
        let y = acc + layout.location.y;
        if id == target {
            return Some(y);
        }
        for &c in &n.children {
            if let Some(found) = walk(s, c, target, y) {
                return Some(found);
            }
        }
        None
    }
    walk(s, s.root, target, 0.0).unwrap_or(0.0)
}

/// Hash a node id to a vibrant RGB color for the layout-debug overlay.
/// Uses Knuth's golden-ratio multiplier so adjacent ids land far apart
/// in hue space — sibling boxes always look distinct.
fn debug_color_for_id(id: u32) -> (u8, u8, u8) {
    let hash = id.wrapping_mul(2_654_435_761);
    let hue = (hash % 360) as f32 / 360.0;
    hsv_to_rgb(hue, 0.7, 0.9)
}

/// Convert HSV (each in 0..1) to 8-bit RGB. Standard formulation —
/// only used by `debug_color_for_id`, no perf concerns.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let h6 = h * 6.0;
    let x = c * (1.0 - ((h6 % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h6 < 1.0 {
        (c, x, 0.0)
    } else if h6 < 2.0 {
        (x, c, 0.0)
    } else if h6 < 3.0 {
        (0.0, c, x)
    } else if h6 < 4.0 {
        (0.0, x, c)
    } else if h6 < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r1 + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).clamp(0.0, 255.0) as u8,
    )
}

/// Encode a Rust string as a valid JS string literal — `"text"` with
/// quotes/control chars escaped. Used to inline values into the eval
/// snippet that fires onChange.
fn js_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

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
mod native;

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
    // ── Networking events (from native/net.rs's tokio runtime) ──
    /// HTTP response headers received. Resolves the fetch() Promise.
    FetchHeaders { id: u32, status: u16, headers_json: String },
    /// HTTP response body chunk. Pushed to the Response's stream reader.
    FetchChunk { id: u32, data: Vec<u8> },
    /// HTTP response stream ended cleanly.
    FetchEnd { id: u32 },
    /// HTTP request failed (network error, TLS, parse, abort).
    FetchError { id: u32, message: String },
    /// WebSocket connection established.
    WsOpen { id: u32 },
    /// WebSocket text or binary message received.
    WsMessage { id: u32, data: Vec<u8>, is_text: bool },
    /// WebSocket closed (clean or otherwise).
    WsClose { id: u32, code: u16, reason: String },
    /// WebSocket connection error.
    WsError { id: u32, message: String },
    // ── PTY events (from native/pty.rs reader threads) ──
    /// New PTY output bytes have been buffered. JS drains them via
    /// `__cm_pty_read(id)` (base64). The main loop's handler eval's
    /// a JS dispatcher so push-mode apps don't have to poll.
    PtyOutput { id: u32 },
    /// PTY child exited (EOF on the master read). JS-side terminal
    /// emulators flip their session state to "closed" here.
    PtyExit { id: u32 },
    // ── Window control (invoke channel forwards to these) ──
    /// Show, hide, minimize, maximize, restore, toggle-maximize, close.
    WindowOp(WindowOp),
    /// Set the window title.
    WindowSetTitle(String),
    /// Fullscreen toggle. true = enter, false = exit.
    WindowSetFullscreen(bool),
    /// Begin a drag-move from the current cursor position. tao only
    /// allows drag_window() from the event loop thread, so JS-side
    /// `data-carbon-drag-region` mousedown handlers post this instead of
    /// calling directly.
    WindowStartDrag,
}

#[derive(Debug, Clone, Copy)]
pub enum WindowOp {
    Show,
    Hide,
    Minimize,
    Maximize,
    Unmaximize,
    Restore,
    ToggleMaximize,
    Close,
    Focus,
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
///
/// Split into two phases so the disk read + lz4 decompress can run on a
/// worker thread while the main thread builds the OS window. `read_bundle`
/// is Send and side-effect-free; `eval_bundle_src` requires the main JS
/// context and must run on the thread that owns it.
struct BundleSrc {
    bytes: Vec<u8>,
    is_bytecode: bool,
}

fn read_bundle(path: &PathBuf) -> Result<BundleSrc> {
    let raw = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let path_str = path.to_string_lossy();
    let is_zst = path_str.ends_with(".qbc.zst");
    let is_bytecode = is_zst || path_str.ends_with(".qbc");
    let bytes: Vec<u8> = if is_zst {
        if raw.len() < 4 {
            return Err(anyhow!("bundle .qbc.zst too short ({} B)", raw.len()));
        }
        let uncompressed_len = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        lz4_flex::decompress(&raw[4..], uncompressed_len)
            .map_err(|e| anyhow!("lz4 decompress {}: {e}", path.display()))?
    } else {
        raw
    };
    Ok(BundleSrc { bytes, is_bytecode })
}

fn eval_bundle_src(js_ctx: &JsContext, src: &BundleSrc) -> Result<()> {
    let is_bytecode = src.is_bytecode;
    let src = &src.bytes;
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
            // top-level const/let from a previous load. Also wrap in a
            // try/catch that promotes thrown primitives (null, undefined,
            // strings) into Error objects with a stack trace — those are
            // hostile to diagnose otherwise because QuickJS only surfaces
            // the raw value with no location info.
            let mut wrapped = Vec::with_capacity(src.len() + 128);
            wrapped.extend_from_slice(b"(function(){\ntry{\n");
            wrapped.extend_from_slice(&src);
            wrapped.extend_from_slice(
                b"\n}catch(__cm_e){\
                    if(__cm_e==null||typeof __cm_e!=='object'){\
                        var __cm_err=new Error('bundle threw non-error: '+String(__cm_e));\
                        __cm_err.original=__cm_e;\
                        throw __cm_err;\
                    }\
                    if(!__cm_e.stack){__cm_e.stack=(new Error()).stack;}\
                    throw __cm_e;\
                }\n})();",
            );
            match ctx.eval::<(), _>(wrapped.as_slice()) {
                Ok(()) => {}
                Err(e) => {
                    // Exception path: rquickjs `Error::Exception` has the
                    // message stashed in the ctx; pull it out so we can
                    // surface a useful diagnostic instead of a generic
                    // "Exception generated by QuickJS".
                    eprintln!("[carbon-mini DEBUG] rquickjs error variant: {:?}", e);
                    if matches!(e, rquickjs::Error::Exception) {
                        let exc = ctx.catch();
                        eprintln!("[carbon-mini DEBUG] is_error={} is_object={} is_null={} is_undefined={} is_string={}", exc.is_error(), exc.is_object(), exc.is_null(), exc.is_undefined(), exc.is_string());
                        // Three diagnostic strategies, tried in order:
                        //   1. Error-shaped object: read .message + .stack
                        //   2. Any other object: read .message; fall back to JSON-ish dump
                        //   3. Primitive / null: convert to string + include type tag
                        let details: String = if let Some(ex_obj) = exc.clone().into_object() {
                            let msg: Option<String> = ex_obj.get("message").ok();
                            let stack: Option<String> = ex_obj.get("stack").ok();
                            let name: Option<String> = ex_obj.get("name").ok();
                            match (name, msg, stack) {
                                (Some(n), Some(m), Some(s)) => format!("{n}: {m}\n{s}"),
                                (Some(n), Some(m), None) => format!("{n}: {m}"),
                                (None, Some(m), Some(s)) => format!("{m}\n{s}"),
                                (None, Some(m), None) => m,
                                (_, None, Some(s)) => s,
                                _ => {
                                    // Last-ditch: try the value's toString(), then a raw type tag.
                                    let as_str: Option<String> = ctx
                                        .eval::<String, _>(b"__last = arguments[0]; String(__last)".as_slice())
                                        .ok();
                                    as_str.unwrap_or_else(|| format!("{:?}", ex_obj))
                                }
                            }
                        } else {
                            // Primitive throw — get type + string form.
                            let type_str = if exc.is_null() { "null" }
                                else if exc.is_undefined() { "undefined" }
                                else if exc.is_string() { "string" }
                                else if exc.is_number() { "number" }
                                else if exc.is_bool() { "bool" }
                                else { "primitive" };
                            // exc.into_string() consumes the value; clone first.
                            let str_form: String = match exc.clone().into_string() {
                                Some(s) => s.to_string().unwrap_or_default(),
                                None => format!("{:?}", exc),
                            };
                            format!("{type_str}: {str_form}")
                        };
                        return Err(anyhow!("eval bundle threw: {details}"));
                    }
                    return Err(anyhow!("eval bundle: {e}"));
                }
            }
        }
        Ok(())
    })?;
    Ok(())
}

/// Backward-compat wrapper: read + eval in one call. Used by HMR
/// reload (which re-eval's a fresh bundle in the SAME JS context after
/// `__cm_hmr_reset` runs). Cold-start path uses the split form so the
/// disk read can overlap with window creation.
fn load_and_eval_bundle(js_ctx: &JsContext, path: &PathBuf) -> Result<()> {
    let src = read_bundle(path)?;
    eval_bundle_src(js_ctx, &src)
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
    //
    // --window-label <name> + --window-opts <json>: spawned by
    // `__cm_window_open(label, optsJson)` to create a second native
    // window. The child process runs the SAME bundle as the parent;
    // the bundle reads its label via `__cm_window_label()` and renders
    // the appropriate page. opts are forwarded as a free-form JSON
    // string accessible via `__cm_window_opts_json()`. This is the v1
    // multi-window mechanism — process-per-window, naturally isolated,
    // no main-loop refactor required.
    let mut dev_mode = false;
    let mut positional: Option<PathBuf> = None;
    let mut window_label: String = "main".to_string();
    let mut window_opts_json: String = "{}".to_string();
    let mut iter = args.iter().skip(1).peekable();
    while let Some(a) = iter.next() {
        if a == "--dev" {
            dev_mode = true;
        } else if a == "--window-label" {
            if let Some(v) = iter.next() { window_label = v.clone(); }
        } else if a == "--window-opts" {
            if let Some(v) = iter.next() { window_opts_json = v.clone(); }
        } else if !a.starts_with("--") {
            if positional.is_none() {
                positional = Some(PathBuf::from(a));
            }
        }
    }
    // Mirror label + opts into static slots so JS-side host imports
    // resolve them via `__cm_window_label()` / `__cm_window_opts_json()`.
    crate::native::window::set_window_label(window_label.clone());
    crate::native::window::set_window_opts_json(window_opts_json.clone());
    let project_dir = positional.unwrap_or_else(|| std::env::current_dir().unwrap());
    let project_dir = project_dir
        .canonicalize()
        .with_context(|| format!("project dir {}", project_dir.display()))?;

    // Stash project_dir in the paint module's thread-local so background
    // images referenced by relative path resolve correctly.
    paint::set_project_dir(project_dir.clone());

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

    // Disk read + lz4 decompression of the bundle is independent of window
    // creation — both are heavy operations. Run the read on a worker
    // thread overlapped with the ~170 ms `tao` window setup; we'll join
    // when we're ready to eval. Nets ~10-20 ms off cold start at the
    // cost of one short-lived OS thread.
    let bundle_read_handle: Option<std::thread::JoinHandle<Result<BundleSrc>>> =
        bundle_path.as_ref().map(|p| {
            let p = p.clone();
            std::thread::spawn(move || read_bundle(&p))
        });

    prof_zone!("window_init");
    // Mark the process as DPI-UNAWARE on Windows BEFORE we create the
    // event loop / window. This makes tao's inner_size() return values
    // that match the visible window 1:1 (no virtual-vs-physical pixel
    // mismatch), at the cost of a slightly blurry render on HiDPI
    // screens (Windows scales our buffer up). The carbon-mini paint
    // pipeline doesn't yet apply a DPI scale transform to all
    // primitives — making this work properly there is a follow-up.
    #[cfg(target_os = "windows")]
    unsafe {
        // Avoid pulling in winapi crate: call the function via libloading
        // / GetProcAddress would be cleaner, but inline the linker decl.
        // Equivalent to declaring SetProcessDpiAwarenessContext from
        // user32.dll and passing DPI_AWARENESS_CONTEXT_UNAWARE (-1).
        extern "system" {
            fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        }
        // DPI_AWARENESS_CONTEXT_UNAWARE = -1. Returns 0 on failure
        // (e.g. older Windows). Best-effort — failure leaves DPI
        // awareness at the default (per-monitor-aware in newer
        // Windows), which is what we'd get anyway.
        let _ = SetProcessDpiAwarenessContext(-1);
    }
    let event_loop: EventLoop<UserEvent> =
        EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let (mut init_w, mut init_h, mut decorated) = read_window_cfg(&project_dir);
    // Window-opts override: child windows spawned via __cm_window_open
    // pass their requested title/width/height/decorated through this
    // JSON blob. Parsing here lets a single carbon.toml ship one app
    // bundle that paints differently per-window.
    let mut win_title: String = "carbon-mini".to_string();
    let mut win_resizable = true;
    if window_opts_json != "{}" {
        if let Ok(opts) = serde_json::from_str::<serde_json::Value>(&window_opts_json) {
            if let Some(t) = opts.get("title").and_then(|v| v.as_str()) { win_title = t.to_string(); }
            if let Some(w) = opts.get("width").and_then(|v| v.as_f64()) { init_w = w; }
            if let Some(h) = opts.get("height").and_then(|v| v.as_f64()) { init_h = h; }
            if let Some(d) = opts.get("decorated").and_then(|v| v.as_bool()) { decorated = d; }
            if let Some(r) = opts.get("resizable").and_then(|v| v.as_bool()) { win_resizable = r; }
        }
    }
    let window = WindowBuilder::new()
        .with_title(&win_title)
        .with_inner_size(LogicalSize::new(init_w, init_h))
        .with_min_inner_size(LogicalSize::new(320.0, 240.0))
        .with_resizable(win_resizable)
        .with_decorations(decorated)
        .with_visible(false)
        .build(&event_loop)
        .context("building window")?;
    let window = Rc::new(window);
    // Seed the system-theme slot from tao's initial reading. JS
    // queries via __cm_os_theme(); ThemeChanged events update it.
    {
        use tao::window::Theme;
        let theme = match window.theme() {
            Theme::Dark => "dark",
            _ => "light",
        };
        os_theme::set(theme);
    }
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
    // 256 MB heap cap. Earlier we used 16 MB which was enough for tiny
    // hand-written apps but too small for ported real-world apps (terax
    // bundles ~12 MB of bytecode + ~50 MB of runtime React/zod/zustand
    // graph). Hitting the cap surfaces as a confusing InternalError
    // with no message during module init.
    js_rt.set_memory_limit(256 * 1024 * 1024);
    // Larger JS-side stack — same rationale. The default is platform-
    // dependent (often 256 KB on Windows) and big React component
    // trees can recurse deeper than that during initial render.
    js_rt.set_max_stack_size(4 * 1024 * 1024);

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
        // ES2020+ Proxy/WeakRef — required by zustand, immer, framer-motion,
        // and most modern reactivity libraries. Hand-written carbon-mini
        // apps don't need them, but anything ported from a Tauri/Electron
        // app graph almost certainly does. Small fixed binary cost.
        .with::<intrinsic::Proxy>()
        .with::<intrinsic::WeakRef>()
        .build(&js_rt)
        .map_err(|e| anyhow!("js ctx: {e}"))?;
    timing_log("js_runtime_ready", t0);

    register_host_imports(&js_ctx, scene.clone(), proxy.clone(), text_engine.clone())?;
    timing_log("host_imports_registered", t0);

    // Native OS integration imports — fs, process, dialog, shell,
    // clipboard, notification, autostart, window_state, keychain, net.
    // Synchronous OS calls + an async tokio runtime for networking,
    // with results posted back via UserEvent.
    native::register_all(&js_ctx, proxy.clone())?;
    timing_log("native_registered", t0);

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
    let initial_scale = window.scale_factor();
    // Mirror initial size + scale into the @/native/window state slots so
    // JS-side `window.innerWidth/Height` and `devicePixelRatio` resolve
    // correctly on the first paint — without this they'd return 0
    // (the OnceLock default) until the first Resized event fires.
    crate::native::window::set_inner_size(initial_size.width, initial_size.height);
    crate::native::window::set_scale_factor(initial_scale);
    // Layout uses PHYSICAL inner_size so it matches the painter buffer
    // 1:1 — no DPI math, no scaled transforms. Everything in the scene
    // is in physical pixels: the painter draws directly into the
    // softbuffer-allocated buffer of the same dimensions. The cost is
    // that "h-10" maps to 40 physical pixels regardless of DPI (looks
    // a bit smaller than 40-CSS-px on a HiDPI display), which matches
    // the renderer's previous behavior and what the React layout was
    // tested against.
    if let Ok(mut g) = HOST_WINDOW_SIZE.lock() {
        *g = (initial_size.width as f32, initial_size.height as f32);
    }
    // Pull app metadata from carbon.toml if present. This is intentionally
    // best-effort — apps without carbon.toml still get a valid CarbonApp
    // (with empty strings) and the loader simply finds no plugins to load.
    let (cfg_app_name, cfg_app_version) = read_app_metadata(&project_dir);
    crate::native::app::set_metadata(&cfg_app_name, &cfg_app_version);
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
        // Join the pre-read worker. If the read finished while we were
        // building the window + initializing JS, this is a no-op join.
        // If the worker hasn't finished, we block (rare — read+lz4 on a
        // ~300 KB file is normally <10 ms vs. window's ~170 ms).
        let read_result: Result<BundleSrc> = bundle_read_handle
            .map(|h| h.join().map_err(|_| anyhow!("bundle read worker panicked"))?)
            .unwrap_or_else(|| Err(anyhow!("bundle read worker missing for path {}", path.display())));
        match read_result.and_then(|src| eval_bundle_src(&js_ctx, &src)) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("[carbon-mini] bundle load failed: {e:#}");
                install_hardcoded_scene(&scene);
            }
        }
        timing_log("bundle_evaluated", t0);
    } else {
        install_hardcoded_scene(&scene);
        timing_log("hardcoded_scene_installed", t0);
    }

    // Drain QuickJS pending jobs (microtasks). Without this, every
    // Promise.then() / queueMicrotask() / React passive effect just queues
    // up forever — useEffect never fires, fetch().then() never runs, and
    // the app appears stuck at its initial render with state perpetually
    // == initialState. We drain after every JS-touching event (see
    // `drain_js_jobs` calls in the event loop).
    drain_and_flush_react(&js_rt, &js_ctx);
    timing_log("microtasks_drained", t0);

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
                                1.0,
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
    let mut modifiers_state = ModifiersState::empty();
    // System clipboard handle. None on platforms where arboard fails to
    // connect (e.g. some headless environments) — Ctrl+C/V/X then no-op.
    let mut clipboard: Option<arboard::Clipboard> = arboard::Clipboard::new().ok();
    // Tracks the input being drag-selected. Set on MouseInput::Pressed
    // when the click lands on an input, cleared on Released. While Some,
    // CursorMoved updates the caret with `extend=true` so the selection
    // grows from the original anchor to the dragged-to position.
    let mut dragging_input: Option<u32> = None;
    // Node that received the most recent pointer-down. Used to route
    // pointer-move/up events back to the same target while the button is
    // held — matches DOM "implicit pointer capture" semantics. Separate
    // from `dragging_input` because that one is textarea-selection
    // specific; this one fires for any node with onMouseDown/Move/Up.
    let mut pointer_down: Option<u32> = None;
    // Multi-click tracking. A press counts as a continuation of the previous
    // click streak when (a) it lands on the same node within ~500 ms, and
    // (b) the cursor hasn't moved more than ~5 px from the previous press.
    // 1 = caret, 2 = select word, 3 = select all (≥3 wraps back to 1).
    let mut last_click: Option<(Instant, (f32, f32), u32)> = None;
    let mut click_streak: u32 = 0;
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
                // Mirror into the JS-facing window size slot (physical
                // pixels). Layout uses these directly — no DPI scaling
                // in the layout-or-paint pipeline so the buffer
                // dimensions match the layout viewport.
                if let Ok(mut g) = HOST_WINDOW_SIZE.lock() {
                    *g = (w as f32, h as f32);
                }
                // Carbon-native window state mirror — JS callers query
                // __cm_window_is_maximized() / .is_minimized() and
                // expect post-resize truth here.
                crate::native::window::set_is_maximized(window.is_maximized());
                crate::native::window::set_is_minimized(window.is_minimized());
                crate::native::window::set_inner_size(w, h);
                crate::native::window::set_scale_factor(window.scale_factor());
                crate::native::window::bump_resize_tick();
                // Fire any registered JS resize listeners. The dispatcher
                // is installed by the @/native/window TS wrapper.
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(
                    b"globalThis.__cm_window_dispatch_resize && globalThis.__cm_window_dispatch_resize();" as &[u8],
                ));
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
                event: WindowEvent::Focused(focused),
                ..
            } => {
                crate::native::window::set_is_focused(focused);
            }
            Event::WindowEvent {
                event: WindowEvent::CursorMoved { position, .. },
                ..
            } => {
                mouse_pos = (position.x as f32, position.y as f32);
                if std::env::var_os("CARBON_MINI_CLICK_DEBUG").is_some() {
                    eprintln!("[carbon-mini-move] ({:.1}, {:.1})", position.x, position.y);
                }
                // While any pointer-down is in flight, route pointer-move
                // events back to the original target (implicit capture).
                // Fires alongside the input-drag selection logic below
                // because they target different listeners.
                if let Some(pd_id) = pointer_down {
                    let script = format!(
                        "globalThis.__cm_dispatch_pointer && globalThis.__cm_dispatch_pointer({}, \"move\", {}, {}, 0);",
                        pd_id, mouse_pos.0, mouse_pos.1
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes())
                            .map_err(|e| anyhow!("dispatch pointer move: {e}"))?;
                        Ok(())
                    });
                }
                // While the mouse button is held inside an input we
                // extend the selection to the dragged-to character.
                if let Some(drag_id) = dragging_input {
                    let mut s = scene.lock().unwrap();
                    let abs_x = absolute_x(&s, drag_id);
                    let abs_y = absolute_y(&s, drag_id);
                    let local_x = mouse_pos.0 - abs_x;
                    let local_y = mouse_pos.1 - abs_y;
                    let off = s.input_caret_from_xy(
                        drag_id,
                        local_x,
                        local_y,
                        &mut text_engine.borrow_mut(),
                    );
                    s.input_set_caret(drag_id, off, true);
                    s.dirty = true;
                    window.request_redraw();
                }
                // Hover tracking: hit-test the cursor against clickable
                // nodes; if the hovered node changed, mark the scene
                // dirty so paint can swap in *_hover props. Also pick
                // the right OS cursor — pointer over clickable, default
                // elsewhere — so the UI matches what users expect from
                // a real desktop app.
                {
                    let mut s = scene.lock().unwrap();
                    let hit = s.hit_test(mouse_pos.0, mouse_pos.1);
                    if hit != s.hovered {
                        let prev = s.hovered;
                        s.hovered = hit;
                        if std::env::var_os("CARBON_MINI_HOVER_DEBUG").is_some() {
                            let bg_hov = hit.and_then(|i| s.nodes.get(&i)).and_then(|n| n.props.background_hover);
                            let col_hov = hit.and_then(|i| s.nodes.get(&i)).and_then(|n| n.props.color_hover);
                            eprintln!(
                                "[carbon-mini-hover] prev={:?} -> hit={:?} bg_hover={:?} color_hover={:?}",
                                prev, hit, bg_hov.map(|c| format!("#{:08x}", c)), col_hov.map(|c| format!("#{:08x}", c))
                            );
                        }
                        // Hover only flips paint-only props (backgroundHover,
                        // colorHover) — it never changes any node's box. So
                        // it's a `repaint_dirty` event, not a full structural
                        // dirty. Damage rect = bounding box of (old hovered,
                        // new hovered) so we only repaint those two regions.
                        if let Some(id) = prev {
                            if let Some(b) = s.absolute_box(id) {
                                s.add_damage(b.0, b.1, b.2, b.3);
                            }
                        }
                        if let Some(id) = hit {
                            if let Some(b) = s.absolute_box(id) {
                                s.add_damage(b.0, b.1, b.2, b.3);
                            }
                        }
                        s.repaint_dirty = true;
                        window.request_redraw();
                        // Translate the hovered node's `cursor` prop into a
                        // tao CursorIcon. Default: clickable → pointer,
                        // anything else → default arrow.
                        let icon = match hit {
                            Some(id) => match s.nodes.get(&id) {
                                Some(n) => match n.props.cursor.as_deref() {
                                    Some("default") | Some("auto") | Some("inherit") => {
                                        tao::window::CursorIcon::Default
                                    }
                                    Some("pointer") | Some("hand") => {
                                        tao::window::CursorIcon::Hand
                                    }
                                    Some("text") | Some("ibeam") => {
                                        tao::window::CursorIcon::Text
                                    }
                                    Some("crosshair") => tao::window::CursorIcon::Crosshair,
                                    Some("not-allowed") | Some("notallowed") => {
                                        tao::window::CursorIcon::NotAllowed
                                    }
                                    Some("wait") | Some("progress") => {
                                        tao::window::CursorIcon::Progress
                                    }
                                    Some("grab") => tao::window::CursorIcon::Grab,
                                    Some("grabbing") => tao::window::CursorIcon::Grabbing,
                                    Some("col-resize") | Some("colresize") => {
                                        tao::window::CursorIcon::ColResize
                                    }
                                    Some("row-resize") | Some("rowresize") => {
                                        tao::window::CursorIcon::RowResize
                                    }
                                    // No explicit cursor — clickable nodes
                                    // get the pointer hand by default.
                                    _ if n.props.clickable => {
                                        tao::window::CursorIcon::Hand
                                    }
                                    _ => tao::window::CursorIcon::Default,
                                },
                                None => tao::window::CursorIcon::Default,
                            },
                            None => tao::window::CursorIcon::Default,
                        };
                        window.set_cursor_icon(icon);
                    }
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
                let (hit, drag_region) = {
                    let s = scene.lock().unwrap();
                    (
                        s.hit_test(mouse_pos.0, mouse_pos.1),
                        s.hit_test_drag_region(mouse_pos.0, mouse_pos.1),
                    )
                };
                if std::env::var_os("CARBON_MINI_CLICK_DEBUG").is_some() {
                    eprintln!(
                        "[carbon-mini-click] mouse=({:.1}, {:.1}) hit={:?} drag_region={:?}",
                        mouse_pos.0, mouse_pos.1, hit, drag_region
                    );
                    // ALWAYS dump the node-stack under the cursor (not just on misses)
                    // so we can correlate "hit=Some(X)" with which clickables existed at
                    // that point. Helps catch buttons-without-onClick bugs.
                    {
                        let s = scene.lock().unwrap();
                        let (mx, my) = mouse_pos;
                        let mut hits: Vec<(u32, String, f32, f32, f32, f32, bool, bool)> = Vec::new();
                        fn collect(
                            s: &crate::scene::Scene,
                            id: u32,
                            ox: f32, oy: f32,
                            mx: f32, my: f32,
                            out: &mut Vec<(u32, String, f32, f32, f32, f32, bool, bool)>,
                        ) {
                            let Some(n) = s.nodes.get(&id) else { return; };
                            let Some(layout) = n.computed_layout else { return; };
                            let nx = ox + layout.location.x;
                            let ny = oy + layout.location.y;
                            let nw = layout.size.width;
                            let nh = layout.size.height;
                            if mx >= nx && my >= ny && mx <= nx + nw && my <= ny + nh {
                                out.push((id, n.tag.clone(), nx, ny, nw, nh, n.props.clickable, n.props.drag_region));
                                for &c in &n.children {
                                    collect(s, c, nx, ny, mx, my, out);
                                }
                            }
                        }
                        collect(&s, s.root, 0.0, 0.0, mx, my, &mut hits);
                        eprintln!("[carbon-mini-click]   stack ({:.0},{:.0}):", mx, my);
                        for (id, tag, nx, ny, nw, nh, cl, dr) in hits.iter().rev().take(8) {
                            eprintln!("    id={} tag={} box=({:.0},{:.0}) {:.0}x{:.0} clickable={} drag={}", id, tag, nx, ny, nw, nh, cl, dr);
                        }
                    }
                    if false {
                        let s = scene.lock().unwrap();
                        let (mx, my) = mouse_pos;
                        let mut hits: Vec<(u32, &str, f32, f32, f32, f32, bool, bool)> = Vec::new();
                        fn collect<'a>(
                            s: &'a crate::scene::Scene,
                            id: u32,
                            ox: f32, oy: f32,
                            mx: f32, my: f32,
                            out: &mut Vec<(u32, &'a str, f32, f32, f32, f32, bool, bool)>,
                        ) {
                            let Some(n) = s.nodes.get(&id) else { return; };
                            let Some(layout) = n.computed_layout else { return; };
                            let nx = ox + layout.location.x;
                            let ny = oy + layout.location.y;
                            let nw = layout.size.width;
                            let nh = layout.size.height;
                            if mx >= nx && my >= ny && mx <= nx + nw && my <= ny + nh {
                                out.push((id, n.tag.as_str(), nx, ny, nw, nh, n.props.clickable, n.props.drag_region));
                                for &c in &n.children {
                                    collect(s, c, nx, ny, mx, my, out);
                                }
                            }
                        }
                        collect(&s, s.root, 0.0, 0.0, mx, my, &mut hits);
                        eprintln!("[carbon-mini-click]   nodes containing point ({:.0},{:.0}):", mx, my);
                        for (id, tag, nx, ny, nw, nh, cl, dr) in hits.iter().rev().take(15) {
                            eprintln!("    id={} tag={} box=({:.0},{:.0}) {:.0}x{:.0} clickable={} drag={}", id, tag, nx, ny, nw, nh, cl, dr);
                        }
                    }
                }
                // Drag region wins ONLY when nothing clickable was hit.
                // `hit_test_drag_region` already guards against this, but
                // we double-check to be explicit. Calling drag_window()
                // here starts an OS-level move loop; this thread returns
                // to the event loop immediately while the OS drives the
                // drag until the user releases the mouse.
                if hit.is_none() && drag_region.is_some() {
                    let _ = window.drag_window();
                    // Don't fall through to the click-handler path —
                    // drag-region presses don't fire JS click events.
                    // Return from this closure call; the next OS event
                    // will dispatch a fresh invocation.
                    return;
                }
                if let Some(node_id) = hit {
                    // Update focus + position caret if the clicked node is
                    // an input. We compute box-local x by subtracting the
                    // cumulative parent offset and padding before handing
                    // to the caret hit-test.
                    let (is_input, box_x_local) = {
                        let s = scene.lock().unwrap();
                        let n = s.nodes.get(&node_id).cloned();
                        match n.as_ref().map(|n| n.kind.clone()) {
                            Some(scene::NodeKind::Input)
                            | Some(scene::NodeKind::Textarea) => {
                                // Walk up the tree to compute the node's
                                // absolute screen x-position from layout
                                // locations.
                                let abs_x = absolute_x(&s, node_id);
                                (true, mouse_pos.0 - abs_x)
                            }
                            _ => (false, 0.0),
                        }
                    };
                    if is_input {
                        // Multi-click: count this press as part of a streak
                        // when it lands on the same input fast enough and
                        // close enough to the previous one.
                        let now = Instant::now();
                        let same_target = last_click
                            .as_ref()
                            .map(|(t, p, n)| {
                                *n == node_id
                                    && now.duration_since(*t).as_millis() < 500
                                    && (mouse_pos.0 - p.0).abs() < 5.0
                                    && (mouse_pos.1 - p.1).abs() < 5.0
                            })
                            .unwrap_or(false);
                        click_streak = if same_target { click_streak + 1 } else { 1 };
                        if click_streak > 3 {
                            click_streak = 1;
                        }
                        last_click = Some((now, mouse_pos, node_id));

                        let mut s = scene.lock().unwrap();
                        s.focused = Some(node_id);
                        let extend = modifiers_state.shift_key();
                        // Pass mouse Y too so multi-line textareas know
                        // which line was clicked.
                        let abs_y = absolute_y(&s, node_id);
                        let local_y = mouse_pos.1 - abs_y;
                        let off = s.input_caret_from_xy(
                            node_id,
                            box_x_local,
                            local_y,
                            &mut text_engine.borrow_mut(),
                        );
                        match click_streak {
                            2 => {
                                // Double click: select the word at the
                                // hit-tested offset.
                                s.input_select_word(node_id, off);
                                // Drag from a double-click extends by
                                // word — disable for now and just leave
                                // the word selected.
                                dragging_input = None;
                            }
                            3 => {
                                // Triple click: select everything in this
                                // input. Matches what most OS text inputs
                                // do for `<input>`; for `<textarea>`,
                                // selecting the line is common too, but
                                // "all" is the simplest and most
                                // predictable here.
                                s.input_select_all(node_id);
                                dragging_input = None;
                            }
                            _ => {
                                s.input_set_caret(node_id, off, extend);
                                // Mark this input as "currently being
                                // drag-selected" so subsequent
                                // CursorMoved events extend the
                                // selection until mouse up.
                                dragging_input = Some(node_id);
                            }
                        }
                        s.dirty = true;
                        window.request_redraw();
                    } else {
                        // Clicking outside any input clears focus.
                        let mut s = scene.lock().unwrap();
                        if s.focused.is_some() {
                            s.focused = None;
                            s.dirty = true;
                            window.request_redraw();
                        }
                    }
                    let script = format!(
                        "globalThis.__cm_dispatch_click && globalThis.__cm_dispatch_click({});\nglobalThis.__cm_dispatch_pointer && globalThis.__cm_dispatch_pointer({}, \"down\", {}, {}, 0);",
                        node_id, node_id, mouse_pos.0, mouse_pos.1
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes())
                            .map_err(|e| anyhow!("dispatch click: {e}"))?;
                        Ok(())
                    });
                    // Click handlers commonly setState → schedule a render.
                    // Drain queued microtasks now so the render commits
                    // (and useEffects fire) before next user input.
                    drain_and_flush_react(&js_rt, &js_ctx);
                    pointer_down = Some(node_id);
                } else {
                    // Clicked into empty space — drop focus.
                    let mut s = scene.lock().unwrap();
                    if s.focused.is_some() {
                        s.focused = None;
                        s.dirty = true;
                        window.request_redraw();
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::ModifiersChanged(mods),
                ..
            } => {
                modifiers_state = mods;
            }
            Event::WindowEvent {
                event: WindowEvent::ThemeChanged(theme),
                ..
            } => {
                use tao::window::Theme;
                let name = match theme {
                    Theme::Dark => "dark",
                    _ => "light",
                };
                os_theme::set(name);
                let script = format!(
                    "globalThis.__cm_dispatch_theme_changed && globalThis.__cm_dispatch_theme_changed(\"{}\");",
                    name
                );
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    Ok(())
                });
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(focused),
                ..
            } => {
                let script = format!(
                    "globalThis.__cm_dispatch_window_focus && globalThis.__cm_dispatch_window_focus({});",
                    focused
                );
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    Ok(())
                });
            }
            Event::WindowEvent {
                event: WindowEvent::HoveredFile(path),
                ..
            } => {
                // OS drag-hover: file is being dragged across the window
                // (one event per file). Forwarded as a single 'enter'
                // dispatch — JS-side handlers can aggregate.
                let path_str = path.to_string_lossy().to_string();
                let path_json = serde_json::to_string(&path_str)
                    .unwrap_or_else(|_| "\"\"".into());
                let script = format!(
                    "globalThis.__cm_dispatch_file_drag && globalThis.__cm_dispatch_file_drag('enter', {});",
                    path_json
                );
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    Ok(())
                });
            }
            Event::WindowEvent {
                event: WindowEvent::HoveredFileCancelled,
                ..
            } => {
                // Drag exited the window without dropping — fire 'leave'
                // with no path so JS handlers can reset visual state.
                let script = "globalThis.__cm_dispatch_file_drag && globalThis.__cm_dispatch_file_drag('leave', null);";
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    Ok(())
                });
            }
            Event::WindowEvent {
                event: WindowEvent::DroppedFile(path),
                ..
            } => {
                // File dropped onto the window. tao fires one event per
                // file — JS sees one 'drop' dispatch per file. Apps that
                // want a "drop session complete" signal can debounce in
                // JS (the events arrive in the same event-loop tick).
                let path_str = path.to_string_lossy().to_string();
                let path_json = serde_json::to_string(&path_str)
                    .unwrap_or_else(|_| "\"\"".into());
                let script = format!(
                    "globalThis.__cm_dispatch_file_drag && globalThis.__cm_dispatch_file_drag('drop', {});",
                    path_json
                );
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    Ok(())
                });
            }
            Event::WindowEvent {
                event:
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        button: MouseButton::Right,
                        ..
                    },
                ..
            } => {
                // Right-click → hit-test → dispatch context-menu event
                // to JS at the cursor position. App handlers can show a
                // floating menu via createPortal + absolute positioning.
                let hit = {
                    let s = scene.lock().unwrap();
                    s.hit_test(mouse_pos.0, mouse_pos.1)
                };
                let hit_arg = match hit {
                    Some(id) => id.to_string(),
                    None => "null".to_string(),
                };
                let script = format!(
                    "globalThis.__cm_dispatch_context_menu && globalThis.__cm_dispatch_context_menu({}, {}, {});",
                    hit_arg, mouse_pos.0, mouse_pos.1
                );
                let _ = js_ctx.with(|ctx| -> Result<()> {
                    let _ = ctx.eval::<(), _>(script.as_bytes());
                    Ok(())
                });
            }
            Event::WindowEvent {
                event:
                    WindowEvent::MouseInput {
                        state: ElementState::Released,
                        button: MouseButton::Left,
                        ..
                    },
                ..
            } => {
                // Drag-select complete — anchor stays where it was,
                // caret stays at last hit-test position.
                dragging_input = None;
                if let Some(pd_id) = pointer_down.take() {
                    let script = format!(
                        "globalThis.__cm_dispatch_pointer && globalThis.__cm_dispatch_pointer({}, \"up\", {}, {}, 0);",
                        pd_id, mouse_pos.0, mouse_pos.1
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes())
                            .map_err(|e| anyhow!("dispatch pointer up: {e}"))?;
                        Ok(())
                    });
                }
            }
            Event::WindowEvent {
                event: WindowEvent::KeyboardInput { event: key_event, .. },
                ..
            } => {
                if key_event.state != ElementState::Pressed {
                    return;
                }
                // App-level keyboard dispatch: forward the event to a
                // JS listener so apps can implement shortcuts without
                // hijacking the focused-input dispatch below. Listeners
                // see every keydown; modifier-key state is encoded in
                // the args. The dispatcher is a no-op if no app code
                // registered a handler.
                {
                    let key_label = match &key_event.logical_key {
                        Key::Character(s) => s.to_string(),
                        Key::Enter => "Enter".to_string(),
                        Key::Escape => "Escape".to_string(),
                        Key::Tab => "Tab".to_string(),
                        Key::Backspace => "Backspace".to_string(),
                        Key::Delete => "Delete".to_string(),
                        Key::ArrowUp => "ArrowUp".to_string(),
                        Key::ArrowDown => "ArrowDown".to_string(),
                        Key::ArrowLeft => "ArrowLeft".to_string(),
                        Key::ArrowRight => "ArrowRight".to_string(),
                        Key::Space => " ".to_string(),
                        Key::Home => "Home".to_string(),
                        Key::End => "End".to_string(),
                        Key::PageUp => "PageUp".to_string(),
                        Key::PageDown => "PageDown".to_string(),
                        Key::F1 => "F1".to_string(),
                        Key::F2 => "F2".to_string(),
                        Key::F3 => "F3".to_string(),
                        Key::F4 => "F4".to_string(),
                        Key::F5 => "F5".to_string(),
                        Key::F6 => "F6".to_string(),
                        Key::F7 => "F7".to_string(),
                        Key::F8 => "F8".to_string(),
                        Key::F9 => "F9".to_string(),
                        Key::F10 => "F10".to_string(),
                        Key::F11 => "F11".to_string(),
                        Key::F12 => "F12".to_string(),
                        other => format!("{:?}", other),
                    };
                    let key_json = serde_json::to_string(&key_label)
                        .unwrap_or_else(|_| "\"\"".into());
                    let script = format!(
                        "globalThis.__cm_dispatch_keydown && globalThis.__cm_dispatch_keydown({},{},{},{},{});",
                        key_json,
                        modifiers_state.control_key(),
                        modifiers_state.shift_key(),
                        modifiers_state.alt_key(),
                        modifiers_state.super_key(),
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        let _ = ctx.eval::<(), _>(script.as_bytes());
                        Ok(())
                    });
                }
                // Global keybinds — checked BEFORE the focused-input
                // dispatch so they trigger no matter what's focused.
                if modifiers_state.control_key() {
                    let is_space = matches!(&key_event.logical_key, Key::Space)
                        || matches!(
                            &key_event.logical_key,
                            Key::Character(s) if &**s == " "
                        );
                    if is_space {
                        let mut s = scene.lock().unwrap();
                        s.debug_layout = !s.debug_layout;
                        s.dirty = true;
                        eprintln!(
                            "[carbon-mini] layout debug overlay: {}",
                            if s.debug_layout { "ON" } else { "OFF" }
                        );
                        window.request_redraw();
                        return;
                    }
                }
                let focused = scene.lock().unwrap().focused;
                let fid = match focused {
                    Some(f) => f,
                    None => return,
                };
                let kind = scene
                    .lock()
                    .unwrap()
                    .nodes
                    .get(&fid)
                    .map(|n| n.kind.clone());
                if !matches!(
                    kind,
                    Some(scene::NodeKind::Input) | Some(scene::NodeKind::Textarea)
                ) {
                    return;
                }
                let is_textarea = matches!(kind, Some(scene::NodeKind::Textarea));
                let ctrl = modifiers_state.control_key();
                let shift = modifiers_state.shift_key();
                let mut value_changed: Option<String> = None;
                let mut s = scene.lock().unwrap();

                match &key_event.logical_key {
                    Key::Backspace => {
                        value_changed = s.input_backspace(fid);
                    }
                    Key::Delete => {
                        value_changed = s.input_delete(fid);
                    }
                    Key::ArrowLeft => {
                        s.input_move_caret(fid, scene::CaretMove::Left, shift);
                    }
                    Key::ArrowRight => {
                        s.input_move_caret(fid, scene::CaretMove::Right, shift);
                    }
                    Key::ArrowUp => {
                        if is_textarea {
                            let mw = s.editor_inner_width(fid);
                            s.input_move_caret_vertical(
                                fid,
                                true,
                                shift,
                                mw,
                                &mut text_engine.borrow_mut(),
                            );
                        }
                    }
                    Key::ArrowDown => {
                        if is_textarea {
                            let mw = s.editor_inner_width(fid);
                            s.input_move_caret_vertical(
                                fid,
                                false,
                                shift,
                                mw,
                                &mut text_engine.borrow_mut(),
                            );
                        }
                    }
                    Key::Home => {
                        s.input_move_caret(fid, scene::CaretMove::Home, shift);
                    }
                    Key::End => {
                        s.input_move_caret(fid, scene::CaretMove::End, shift);
                    }
                    Key::Enter if is_textarea => {
                        value_changed = s.input_insert_str(fid, "\n");
                    }
                    Key::Tab => {
                        // Tab / Shift+Tab traverses focus between Input /
                        // Textarea nodes in DOM order — same as a browser.
                        // Wraps at both ends. Caret jumps to start of the
                        // newly-focused input; selection cleared.
                        let focusables = s.focusable_inputs();
                        if !focusables.is_empty() {
                            let cur_idx =
                                focusables.iter().position(|id| *id == fid).unwrap_or(0);
                            let next_idx = if shift {
                                if cur_idx == 0 { focusables.len() - 1 } else { cur_idx - 1 }
                            } else {
                                (cur_idx + 1) % focusables.len()
                            };
                            let next_id = focusables[next_idx];
                            s.focused = Some(next_id);
                            // Caret to start, anchor too (no selection).
                            s.input_set_caret(next_id, 0, false);
                            s.dirty = true;
                        }
                    }
                    Key::Character(ch) if ctrl => {
                        // Ctrl+letter — clipboard / select-all / undo /
                        // redo shortcuts.
                        let ch_lower = ch.to_ascii_lowercase();
                        match ch_lower.as_str() {
                            "z" => {
                                value_changed = if shift {
                                    s.input_redo(fid)
                                } else {
                                    s.input_undo(fid)
                                };
                            }
                            "y" => {
                                value_changed = s.input_redo(fid);
                            }
                            "a" => s.input_select_all(fid),
                            "c" => {
                                if let Some(cb) = clipboard.as_mut() {
                                    let sel = s.input_selected_text(fid);
                                    if !sel.is_empty() {
                                        let _ = cb.set_text(sel);
                                    }
                                }
                            }
                            "x" => {
                                if let Some(cb) = clipboard.as_mut() {
                                    let sel = s.input_selected_text(fid);
                                    if !sel.is_empty() {
                                        let _ = cb.set_text(sel);
                                        value_changed = s.input_backspace(fid);
                                    }
                                }
                            }
                            "v" => {
                                if let Some(cb) = clipboard.as_mut() {
                                    if let Ok(t) = cb.get_text() {
                                        // Single-line input: strip newlines.
                                        let to_paste: String = if is_textarea {
                                            t
                                        } else {
                                            t.replace(['\n', '\r'], " ")
                                        };
                                        value_changed =
                                            s.input_insert_str(fid, &to_paste);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    Key::Character(ch) if !ctrl => {
                        // Plain typed character (already accounts for Shift
                        // via the OS keyboard layout — `ch` is already "A"
                        // when shift is held).
                        value_changed = s.input_insert_str(fid, ch);
                    }
                    _ => {
                        // Fall back to KeyEvent.text — covers OEM keys,
                        // dead-key composition output, etc.
                        if !ctrl {
                            if let Some(t) = &key_event.text {
                                if !t.is_empty()
                                    && !t.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
                                {
                                    value_changed = s.input_insert_str(fid, t);
                                }
                            }
                        }
                    }
                }
                drop(s);

                // Notify React/Solid via __cm_dispatch_input(id, value).
                if let Some(v) = value_changed {
                    let escaped = js_string_literal(&v);
                    let script = format!(
                        "globalThis.__cm_dispatch_input && globalThis.__cm_dispatch_input({},{});",
                        fid, escaped
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes())
                            .map_err(|e| anyhow!("dispatch input: {e}"))?;
                        Ok(())
                    });
                    drain_js_jobs(&js_rt);
                }
                window.request_redraw();
            }
            Event::WindowEvent {
                event: WindowEvent::MouseWheel { delta, .. },
                ..
            } => {
                // Pixel delta works for trackpads; LineDelta needs
                // multiplying by a per-line height. We use 32 logical
                // pixels per line as a sensible UI default (matches the
                // tiny-skia text line-heights we emit).
                let dy = match delta {
                    tao::event::MouseScrollDelta::PixelDelta(p) => p.y as f32,
                    tao::event::MouseScrollDelta::LineDelta(_, lines) => lines * 32.0,
                    _ => 0.0,
                };
                if std::env::var_os("CARBON_MINI_SCROLL_DEBUG").is_some() {
                    eprintln!(
                        "[carbon-mini-wheel] delta={:?} dy={:.1} mouse=({:.1},{:.1})",
                        delta, dy, mouse_pos.0, mouse_pos.1
                    );
                }
                if dy.abs() > 0.0 {
                    let mut s = scene.lock().unwrap();
                    let target = s.hit_test_scrollable(mouse_pos.0, mouse_pos.1);
                    if std::env::var_os("CARBON_MINI_SCROLL_DEBUG").is_some() {
                        eprintln!("[carbon-mini-wheel] target={:?}", target);
                    }
                    if let Some(node_id) = target {
                        let cur = s.scroll_y(node_id);
                        // Scroll feels right when wheel-down moves content
                        // up: dy>0 (away-from-user) on Windows means
                        // scroll_y should DECREASE; dy<0 (toward-user)
                        // means scroll_y should INCREASE. So we subtract.
                        let new_y = s.set_scroll_y(node_id, cur - dy);
                        if std::env::var_os("CARBON_MINI_SCROLL_DEBUG").is_some() {
                            eprintln!(
                                "[carbon-mini-wheel] node={} {:.1} -> {:.1}",
                                node_id, cur, new_y
                            );
                        }
                        window.request_redraw();
                    }
                }
            }
            Event::UserEvent(UserEvent::RequestPaint) => {
                window.request_redraw();
            }
            Event::UserEvent(UserEvent::FetchHeaders { id, status, headers_json }) => {
                // headers_json is already a valid JSON array literal, so
                // it's a legal JS expression — splice it directly into
                // the dispatch call instead of double-stringifying.
                let script = format!(
                    "globalThis.__cm_fetch_dispatch_headers && globalThis.__cm_fetch_dispatch_headers({},{},{});",
                    id, status, headers_json,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::FetchChunk { id, data }) => {
                use base64::Engine;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
                let script = format!(
                    "globalThis.__cm_fetch_dispatch_chunk && globalThis.__cm_fetch_dispatch_chunk({},\"{}\");",
                    id, b64,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::FetchEnd { id }) => {
                let script = format!(
                    "globalThis.__cm_fetch_dispatch_end && globalThis.__cm_fetch_dispatch_end({});",
                    id,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::FetchError { id, message }) => {
                let msg = serde_json::to_string(&message).unwrap_or_else(|_| "\"\"".to_string());
                let script = format!(
                    "globalThis.__cm_fetch_dispatch_error && globalThis.__cm_fetch_dispatch_error({},{});",
                    id, msg,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::WsOpen { id }) => {
                let script = format!(
                    "globalThis.__cm_ws_dispatch_open && globalThis.__cm_ws_dispatch_open({});",
                    id,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::WsMessage { id, data, is_text }) => {
                use base64::Engine;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
                let script = format!(
                    "globalThis.__cm_ws_dispatch_message && globalThis.__cm_ws_dispatch_message({},\"{}\",{});",
                    id, b64, is_text,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::WsClose { id, code, reason }) => {
                let reason_json = serde_json::to_string(&reason).unwrap_or_else(|_| "\"\"".to_string());
                let script = format!(
                    "globalThis.__cm_ws_dispatch_close && globalThis.__cm_ws_dispatch_close({},{},{});",
                    id, code, reason_json,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::WsError { id, message }) => {
                let msg = serde_json::to_string(&message).unwrap_or_else(|_| "\"\"".to_string());
                let script = format!(
                    "globalThis.__cm_ws_dispatch_error && globalThis.__cm_ws_dispatch_error({},{});",
                    id, msg,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
            }
            Event::UserEvent(UserEvent::PtyOutput { id }) => {
                let script = format!(
                    "globalThis.__cm_pty_dispatch_output && globalThis.__cm_pty_dispatch_output({});",
                    id,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
                drain_and_flush_react(&js_rt, &js_ctx);
                window.request_redraw();
            }
            Event::UserEvent(UserEvent::PtyExit { id }) => {
                let script = format!(
                    "globalThis.__cm_pty_dispatch_exit && globalThis.__cm_pty_dispatch_exit({});",
                    id,
                );
                let _ = js_ctx.with(|ctx| ctx.eval::<(), _>(script.as_bytes()));
                drain_and_flush_react(&js_rt, &js_ctx);
                window.request_redraw();
            }
            Event::UserEvent(UserEvent::WindowOp(op)) => {
                use crate::WindowOp::*;
                match op {
                    Show => window.set_visible(true),
                    Hide => window.set_visible(false),
                    Minimize => window.set_minimized(true),
                    Maximize => window.set_maximized(true),
                    Unmaximize => window.set_maximized(false),
                    ToggleMaximize => window.set_maximized(!window.is_maximized()),
                    Restore => {
                        window.set_minimized(false);
                        window.set_visible(true);
                    }
                    Focus => window.set_focus(),
                    Close => *control_flow = ControlFlow::Exit,
                }
            }
            Event::UserEvent(UserEvent::WindowSetTitle(title)) => {
                window.set_title(&title);
            }
            Event::UserEvent(UserEvent::WindowSetFullscreen(on)) => {
                if on {
                    window.set_fullscreen(Some(tao::window::Fullscreen::Borderless(None)));
                } else {
                    window.set_fullscreen(None);
                }
            }
            Event::UserEvent(UserEvent::WindowStartDrag) => {
                // Begins an OS-level move loop. Returns immediately;
                // movement is driven by the OS until the user releases
                // the mouse. Errors silently if the window is in a
                // state that doesn't allow drag (e.g. maximized).
                let _ = window.drag_window();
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
                // Also drain JS microtasks so any Promises / passive
                // effects scheduled inside the raf callback run before
                // paint instead of next frame.
                drain_js_jobs(&js_rt);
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
                // Pump JS microtasks again so passive effects scheduled
                // inside raf / setTimeout callbacks fire this frame.
                drain_js_jobs(&js_rt);

                // ─── Damage Tracking ───────────────────────────────────────────
                // Two damage flags: `dirty` forces a layout pass + paint;
                // `repaint_dirty` forces only paint (cached layout reused).
                // Scroll, hover, focus blink — anything that changes pixels
                // without changing any node's box — sets `repaint_dirty`.
                // Idle frames where neither is set short-circuit out.
                let (scene_dirty, repaint_dirty) = {
                    let s = scene.lock().unwrap();
                    (s.dirty, s.repaint_dirty)
                };

                if !scene_dirty && !repaint_dirty && !drained {
                    // Nothing changed and no rAF callbacks — skip entire paint pass.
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
                        // Layout uses the painter buffer's PHYSICAL pixel
                        // size 1:1. No DPI scaling — keeps the paint
                        // pipeline simple and matches what the JS scene
                        // dump reports.
                        let scale_f = 1.0_f32;
                        let _ = scale_f; // reserved for future DPI work
                        {
                            prof_zone!("frame_layout");
                            let mut scene_g = scene.lock().unwrap();
                            scene_g.compute_layout(w as f32, h as f32, &mut text_engine.borrow_mut());
                        }
                        // Two paint modes:
                        //   * Scoped: !dirty && dirty_rect.is_some()
                        //     Fast path. Skip whole-pixmap clear; instead
                        //     erase ONLY the damage rect (so old text /
                        //     stale pixels inside it are guaranteed gone)
                        //     and let paint_node's cull skip everything
                        //     outside it.
                        //   * Full: dirty=true (or no scoped damage)
                        //     Slow path. clear_white the whole pixmap and
                        //     paint everything. Must NULL the dirty_rect
                        //     before paint, otherwise the paint_node cull
                        //     would treat a stale rect from a prior
                        //     scroll as the current damage and skip nodes
                        //     that need to repaint.
                        let scoped_damage = {
                            let s = scene.lock().unwrap();
                            !s.dirty && s.dirty_rect.is_some()
                        };
                        if scoped_damage {
                            // Erase only the damage rect to white. This
                            // hard-resets pixels in the rect before paint
                            // so any text / chip / glyph from the previous
                            // frame is guaranteed gone, killing the
                            // alpha-stacking artifact that "skip clear +
                            // rely on bg fills" left at edges where the
                            // bg fill didn't fully cover.
                            if let Some((dx, dy, dw, dh)) = scene.lock().unwrap().dirty_rect {
                                if let Some(rect) = Rect::from_xywh(dx, dy, dw.max(0.001), dh.max(0.001)) {
                                    let mut p = Paint::default();
                                    p.set_color_rgba8(255, 255, 255, 255);
                                    p.anti_alias = false;
                                    canvas.pixmap.fill_rect(
                                        rect,
                                        &p,
                                        Transform::identity(),
                                        None,
                                    );
                                }
                            }
                        } else {
                            canvas.clear_white();
                            // Throw away any stale damage rect so the
                            // paint_node cull doesn't apply during a
                            // full-window paint.
                            scene.lock().unwrap().dirty_rect = None;
                        }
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
                            scale_f,
                            &mut text_engine.borrow_mut(),
                        );

                        // Clear all damage flags after successful paint.
                        // Next RedrawRequested will short-circuit unless
                        // something else marks the scene damaged again.
                        {
                            let mut scene_g = scene.lock().unwrap();
                            scene_g.dirty = false;
                            scene_g.repaint_dirty = false;
                            scene_g.dirty_rect = None;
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
    use super::debug_color_for_id;
    use super::scene::{NodeKind, Scene};
    use super::text::TextEngine;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::time::Instant;
    pub use tiny_skia::Pixmap;
    use tiny_skia::{Color, FillRule, Paint, PathBuilder, PixmapPaint, Rect, Transform};

    // Per-thread cache of decoded background images. Each entry maps a
    // logical path (as written in CSS / inline style) to the decoded
    // Pixmap; None means "we tried and failed" — we cache failures too
    // so a missing file doesn't re-disk-poll every frame.
    thread_local! {
        static IMAGE_CACHE: RefCell<HashMap<String, Option<Pixmap>>> =
            RefCell::new(HashMap::new());
        // The project directory, set once at paint setup so the cache
        // can resolve relative paths from CSS without us threading the
        // PathBuf through every paint signature.
        static PROJECT_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    /// Set the project directory used to resolve background-image paths.
    /// Call once at startup; the runtime treats project_dir as immutable
    /// for the lifetime of the process.
    pub fn set_project_dir(p: PathBuf) {
        PROJECT_DIR.with(|cell| *cell.borrow_mut() = Some(p));
    }

    /// Look up the decoded pixmap for `path`. Tries (in order):
    ///   1. http:// or https:// prefix → async_image fetch + decode
    ///      (returns None on first call until the background fetch
    ///      finishes; a RequestPaint event fires on completion so the
    ///      next frame picks up the populated cache).
    ///   2. as-is (allows absolute paths)
    ///   3. <project_dir>/path
    /// Returns None and caches None on any decode failure.
    fn get_image(path: &str) -> Option<Pixmap> {
        // URL path: completely separate cache + decode in async_image.rs.
        // We do NOT touch IMAGE_CACHE for these — that one only holds
        // synchronously-decoded local files.
        // `data:` URLs go through the same module — they're handled
        // synchronously in async_image::get (SVG via resvg, raster via
        // base64+image-crate decoder).
        if path.starts_with("http://")
            || path.starts_with("https://")
            || path.starts_with("data:")
        {
            return crate::async_image::get(path);
        }
        IMAGE_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some(entry) = cache.get(path) {
                return entry.clone();
            }
            let abs_try = std::path::Path::new(path).to_path_buf();
            let candidates: Vec<PathBuf> = PROJECT_DIR.with(|cell| {
                let pd = cell.borrow();
                let mut v = vec![abs_try.clone()];
                if let Some(d) = pd.as_ref() {
                    v.push(d.join(path));
                }
                v
            });
            let decoded = candidates
                .into_iter()
                .find_map(|p| Pixmap::load_png(&p).ok());
            cache.insert(path.to_string(), decoded.clone());
            decoded
        })
    }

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
        scale: f32,
        text_engine: &mut TextEngine,
    ) {
        prof_zone!("frame_paint");
        let pt0 = Instant::now();
        psub("pixmap_provided", pt0);

        {
            prof_zone!("paint_nodes");
            // Initial inheritance: black text 14px is the CSS default. User
            // CSS that sets `color` on .app (or any ancestor of a <text>)
            // overrides this for everything inside.
            // Initial clip is the full pixmap; scrollports narrow it as we
            // descend.
            let pix_h = pixmap.height() as f32;
            let _ = scale; // reserved for future DPI-aware paint
            paint_node(
                scene,
                scene.root,
                0.0,
                0.0,
                0xFF_000000,
                14.0,
                0.0,
                pix_h,
                Transform::identity(),
                pixmap,
                text_engine,
            );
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
        inherited_color: u32,
        inherited_font_size: f32,
        clip_top: f32,
        clip_bottom: f32,
        parent_transform: Transform,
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

        // Skip nodes whose box is fully outside the current clip — they're
        // scrolled out of view and don't contribute pixels. For partially
        // visible nodes we paint normally and rely on per-primitive clip.
        if y + h < clip_top || y > clip_bottom {
            return;
        }
        // Damage-rect cull: if the scene has an active damage rect (set by
        // scroll / hover / focus changes), skip nodes whose box doesn't
        // intersect it. The pixmap retains the previous frame's content
        // outside the damage rect, so culled nodes' previous pixels
        // survive untouched.
        if let Some((dx, dy, dw, dh)) = scene.dirty_rect {
            if x + w < dx || x > dx + dw || y + h < dy || y > dy + dh {
                return;
            }
        }

        // Compose CSS `transform` ops around the node's center, then
        // pre-concat onto the parent's accumulated transform. Applied
        // to: bg fill, border, bg image, SVG content, children. NOT
        // applied to: text glyph blits, caret, scrollbar, debug
        // overlay — those stay axis-aligned (limitation documented in
        // FRAMEWORK_GAPS.md, an offscreen-render pass would fix it).
        let node_transform = if let Some(tlist) = &node.props.transform {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let mut t = Transform::from_translate(-cx, -cy);
            for op in &tlist.0 {
                t = match op {
                    crate::scene::TransformOp::Translate { x: tx, y: ty } => {
                        t.post_concat(Transform::from_translate(*tx, *ty))
                    }
                    crate::scene::TransformOp::Rotate { rad } => {
                        t.post_concat(Transform::from_rotate(rad.to_degrees()))
                    }
                    crate::scene::TransformOp::Scale { x: sx, y: sy } => {
                        t.post_concat(Transform::from_scale(*sx, *sy))
                    }
                };
            }
            t = t.post_concat(Transform::from_translate(cx, cy));
            parent_transform.pre_concat(t)
        } else {
            parent_transform
        };

        // CSS-style inheritance for `color` and `font-size`. See earlier
        // comment — wrapper-vs-text-node split makes this necessary.
        // When this node is the currently-hovered clickable, *_hover
        // overrides win over the base prop.
        let is_hovered = scene.hovered == Some(id);
        let own_color = if is_hovered {
            node.props.color_hover.or(node.props.color)
        } else {
            node.props.color
        };
        let effective_color = own_color.unwrap_or(inherited_color);
        let effective_font_size = node.props.font_size.unwrap_or(inherited_font_size);

        // Box-shadow — outset shadows painted FIRST (behind everything
        // for this node), one per entry in declaration order so the
        // first listed shadow sits on top of subsequent ones in the
        // stack. Inset shadows are handled in a SECOND pass after the
        // background fill so they overlay it (see further down). The
        // blur is a real Gaussian (see `crate::blur`).
        for shadow in node.props.box_shadow.iter().rev() {
            if shadow.inset { continue; }
            let blur_r = shadow.blur.round().max(0.0) as u32;
            let pad = (blur_r as f32) * 2.0 + 4.0; // headroom for blur to bleed
            let sw = (w + shadow.spread * 2.0 + pad * 2.0).max(1.0).ceil() as u32;
            let sh = (h + shadow.spread * 2.0 + pad * 2.0).max(1.0).ceil() as u32;
            if let Some(mut tmp) = tiny_skia::Pixmap::new(sw, sh) {
                let sa = ((shadow.color >> 24) & 0xFF) as u8;
                let sr = ((shadow.color >> 16) & 0xFF) as u8;
                let sg = ((shadow.color >> 8) & 0xFF) as u8;
                let sb = (shadow.color & 0xFF) as u8;
                let mut sp = Paint::default();
                sp.set_color_rgba8(sr, sg, sb, sa);
                sp.anti_alias = node.props.border_radius > 0.0;
                let rect_x = pad;
                let rect_y = pad;
                let rect_w = w + shadow.spread * 2.0;
                let rect_h = h + shadow.spread * 2.0;
                let rr = (node.props.border_radius + shadow.spread.max(0.0)).max(0.0);
                if rr > 0.0 {
                    if let Some(path) = rounded_rect_path(rect_x, rect_y, rect_w, rect_h, rr) {
                        tmp.fill_path(&path, &sp, FillRule::Winding, Transform::identity(), None);
                    }
                } else if let Some(rect) = Rect::from_xywh(rect_x, rect_y, rect_w.max(0.001), rect_h.max(0.001)) {
                    tmp.fill_rect(rect, &sp, Transform::identity(), None);
                }
                crate::blur::box_blur(&mut tmp, blur_r);
                let dst_x = (x - shadow.spread - pad + shadow.offset_x).round() as i32;
                let dst_y = (y - shadow.spread - pad + shadow.offset_y).round() as i32;
                let pp = PixmapPaint::default();
                pixmap.draw_pixmap(dst_x, dst_y, tmp.as_ref(), &pp, Transform::identity(), None);
            }
        }

        // Background — clip the fill rect against the visible y band so
        // scrolled-out portions don't paint over the nav.
        let bg_color = if is_hovered {
            node.props.background_hover.or(node.props.background)
        } else {
            node.props.background
        };
        // Gradient takes precedence over solid color when set.
        let bg_gradient = node.props.background_gradient.as_ref();

        // Clip-path support: when set, paint the bg colour/gradient +
        // bg image into a temp pixmap, mask it to the clip shape via
        // BlendMode::DestinationIn, then blit at the node's origin.
        // Skips the regular bg paths via `clip_handled`. Doesn't clip
        // text or children — those still paint full-size (a known
        // limitation; users wanting full-subtree clipping should pair
        // clip-path with overflow:hidden on a wrapping view).
        let clip_path_def = node.props.clip_path.as_ref();
        let clip_handled = if let Some(cp) = clip_path_def {
            paint_clipped_background(
                pixmap,
                cp,
                x,
                y,
                w,
                h,
                bg_color,
                bg_gradient,
                node.props.background_image.as_deref(),
                node.props.background_size.as_deref(),
                node_transform,
            )
        } else {
            false
        };

        if !clip_handled && (bg_gradient.is_some() || bg_color.is_some()) {
            let mut paint = Paint::default();
            if let Some(g) = bg_gradient {
                // Build a tiny-skia gradient shader fitted to the node's
                // box. Linear: CSS-convention angle (0° = up, clockwise);
                // endpoints sit on the gradient line at the projection
                // of the box's bounding diagonal. Radial: ellipse fitted
                // to the box, "farthest-corner" radius.
                use tiny_skia::{Color, GradientStop, LinearGradient, Point, RadialGradient, SpreadMode};
                let stops: Vec<GradientStop> = g.stops.iter().map(|s| {
                    let a = ((s.color >> 24) & 0xFF) as u8;
                    let r = ((s.color >> 16) & 0xFF) as u8;
                    let gg = ((s.color >> 8) & 0xFF) as u8;
                    let b = (s.color & 0xFF) as u8;
                    GradientStop::new(s.offset, Color::from_rgba8(r, gg, b, a))
                }).collect();
                let shader = match &g.shape {
                    crate::scene::GradientShape::Linear { angle_deg } => {
                        let rad = angle_deg.to_radians();
                        // CSS: 0° = up. Direction vector (sin θ, -cos θ).
                        let dx = rad.sin();
                        let dy = -rad.cos();
                        let cx = x + w * 0.5;
                        let cy = y + h * 0.5;
                        // Gradient line length: w·|sin θ| + h·|cos θ|.
                        let len = (w * dx.abs() + h * dy.abs()).max(0.01);
                        let half = len * 0.5;
                        let start = Point::from_xy(cx - dx * half, cy - dy * half);
                        let end = Point::from_xy(cx + dx * half, cy + dy * half);
                        LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
                    }
                    crate::scene::GradientShape::Radial { cx: rcx, cy: rcy } => {
                        let cx = x + rcx * w;
                        let cy = y + rcy * h;
                        let dx = (rcx.max(1.0 - rcx)) * w;
                        let dy = (rcy.max(1.0 - rcy)) * h;
                        let radius = (dx * dx + dy * dy).sqrt().max(0.01);
                        RadialGradient::new(
                            Point::from_xy(cx, cy),
                            Point::from_xy(cx, cy),
                            radius,
                            stops,
                            SpreadMode::Pad,
                            Transform::identity(),
                        )
                    }
                };
                if let Some(sh) = shader { paint.shader = sh; }
                paint.anti_alias = true;
            } else if let Some(bg) = bg_color {
                let a = ((bg >> 24) & 0xFF) as u8;
                let r = ((bg >> 16) & 0xFF) as u8;
                let gg = ((bg >> 8) & 0xFF) as u8;
                let b = (bg & 0xFF) as u8;
                paint.set_color_rgba8(r, gg, b, a);
                paint.anti_alias = node.props.border_radius > 0.0;
            }

            let clipped_top = y.max(clip_top);
            let clipped_bottom = (y + h).min(clip_bottom);
            let ch = (clipped_bottom - clipped_top).max(0.0);

            // Damage-rect clip: when scoped damage is active, every fill
            // gets clamped to the intersection of (its rect, damage_rect).
            // Without this, a node like the root whose box covers the
            // entire window would happily fill its background over the
            // whole pixmap, erasing the previous frame's content for
            // everything outside the scrolled region. Rounded paths fall
            // back to a clipped axis-aligned fill when not fully inside
            // the damage rect — we can't cheaply clip a path to an
            // arbitrary rect without a Mask, and the rounded corners are
            // gone in the clipped band anyway.
            let clip_dmg = |rx: f32, ry: f32, rw: f32, rh: f32| -> Option<(f32, f32, f32, f32)> {
                if let Some((dx, dy, dw, dh)) = scene.dirty_rect {
                    let l = rx.max(dx);
                    let t = ry.max(dy);
                    let r2 = (rx + rw).min(dx + dw);
                    let b2 = (ry + rh).min(dy + dh);
                    if l >= r2 || t >= b2 { return None; }
                    Some((l, t, r2 - l, b2 - t))
                } else {
                    Some((rx, ry, rw, rh))
                }
            };

            if node.props.border_radius > 0.0 {
                let rr = node.props.border_radius;
                let fully_inside_clip = y >= clip_top && y + h <= clip_bottom;
                let fully_inside_damage = if let Some((dx, dy, dw, dh)) = scene.dirty_rect {
                    x >= dx && y >= dy && x + w <= dx + dw && y + h <= dy + dh
                } else {
                    true
                };
                if fully_inside_clip && fully_inside_damage {
                    if let Some(path) = rounded_rect_path(x, y, w, h, rr) {
                        pixmap.fill_path(
                            &path,
                            &paint,
                            FillRule::Winding,
                            node_transform,
                            None,
                        );
                    }
                } else if ch > 0.0 {
                    paint.anti_alias = false;
                    if let Some((fx, fy, fw, fh)) = clip_dmg(x, clipped_top, w, ch) {
                        if let Some(rect) = Rect::from_xywh(fx, fy, fw.max(0.001), fh.max(0.001)) {
                            pixmap.fill_rect(rect, &paint, node_transform, None);
                        }
                    }
                }
            } else if ch > 0.0 {
                if let Some((fx, fy, fw, fh)) = clip_dmg(x, clipped_top, w, ch) {
                    if let Some(rect) = Rect::from_xywh(fx, fy, fw.max(0.001), fh.max(0.001)) {
                        pixmap.fill_rect(rect, &paint, node_transform, None);
                    }
                }
            }
        }

        // Background image — paint after the fill color so it sits on top.
        // "cover" (default): scale uniformly so the image fills the box,
        // possibly cropping. "stretch": scale x and y independently.
        // Skipped when clip-path already handled the bg pass.
        if !clip_handled {
        if let Some(bg_path) = node.props.background_image.as_ref() {
            if let Some(img) = get_image(bg_path) {
                if w > 0.0 && h > 0.0 && img.width() > 0 && img.height() > 0 {
                    let iw = img.width() as f32;
                    let ih = img.height() as f32;
                    let mode = node
                        .props
                        .background_size
                        .as_deref()
                        .unwrap_or("cover");
                    let (sx, sy, ox, oy) = if mode == "stretch" {
                        (w / iw, h / ih, 0.0_f32, 0.0_f32)
                    } else {
                        // cover: scale up so both axes >= box, then center
                        let s = (w / iw).max(h / ih);
                        let dw = iw * s;
                        let dh = ih * s;
                        (s, s, (w - dw) * 0.5, (h - dh) * 0.5)
                    };
                    // Compose the bg-image positioning transform with the
                    // node's CSS transform so a rotated/scaled view
                    // carries its background image with it.
                    let transform = Transform::from_scale(sx, sy)
                        .post_translate(x + ox, y + oy)
                        .post_concat(node_transform);
                    // Bilinear filter — without this tiny-skia falls back
                    // to nearest-neighbor and the scaled background looks
                    // visibly pixelated against the original PNG. Bicubic
                    // would be sharper still but ~2× the per-pixel cost
                    // and we redraw on every frame the scene is dirty.
                    let mut pp = PixmapPaint::default();
                    pp.quality = tiny_skia::FilterQuality::Bilinear;
                    pixmap.draw_pixmap(0, 0, img.as_ref(), &pp, transform, None);
                }
            }
        }
        } // end if !clip_handled

        // Box-shadow — INSET pass. These paint on top of the
        // background but underneath text/children/border, the way CSS
        // specifies them. Algorithm:
        //   1. Fill a temp pixmap (box size) entirely with shadow colour.
        //   2. Punch out the inner shape (offset opposite to the shadow
        //      direction, shrunk by `spread`) using BlendMode::DestinationOut
        //      — this leaves a "donut" of colour around the cutout.
        //   3. Gaussian blur the donut.
        //   4. Clip the blurred temp to the box's outer rounded-rect shape
        //      via BlendMode::DestinationIn so blur bleed stays inside.
        //   5. Blit at the node's (x, y).
        // The blur math matches the outset path so colour intensity is
        // consistent between inset/outset on the same node.
        if !node.props.box_shadow.is_empty() && w > 0.0 && h > 0.0 {
            use tiny_skia::BlendMode;
            for shadow in node.props.box_shadow.iter().rev() {
                if !shadow.inset { continue; }
                let iw = w.ceil() as u32;
                let ih = h.ceil() as u32;
                if iw == 0 || ih == 0 { continue; }
                if let Some(mut tmp) = tiny_skia::Pixmap::new(iw, ih) {
                    let sa = ((shadow.color >> 24) & 0xFF) as u8;
                    let sr = ((shadow.color >> 16) & 0xFF) as u8;
                    let sg = ((shadow.color >> 8) & 0xFF) as u8;
                    let sb = (shadow.color & 0xFF) as u8;

                    // 1. Fill the temp with shadow colour using the box's
                    //    own rounded-rect shape — that way the donut's
                    //    OUTER edge already follows the corner curve and
                    //    we don't need a separate clip step for the outer
                    //    boundary later.
                    let mut sp = Paint::default();
                    sp.set_color_rgba8(sr, sg, sb, sa);
                    sp.anti_alias = node.props.border_radius > 0.0;
                    let outer_rr = node.props.border_radius.max(0.0);
                    if outer_rr > 0.0 {
                        if let Some(path) = rounded_rect_path(0.0, 0.0, w, h, outer_rr) {
                            tmp.fill_path(&path, &sp, FillRule::Winding, Transform::identity(), None);
                        }
                    } else if let Some(rect) = Rect::from_xywh(0.0, 0.0, w.max(0.001), h.max(0.001)) {
                        tmp.fill_rect(rect, &sp, Transform::identity(), None);
                    }

                    // 2. Punch a hole at the offset+shrunken inner shape.
                    //    CSS: positive offset_x means the shadow falls on
                    //    the LEFT inside (light from the right), so the
                    //    cutout is shifted in the SAME direction as the
                    //    shadow offset.
                    let cut_x = shadow.offset_x + shadow.spread;
                    let cut_y = shadow.offset_y + shadow.spread;
                    let cut_w = w - 2.0 * shadow.spread;
                    let cut_h = h - 2.0 * shadow.spread;
                    if cut_w > 0.0 && cut_h > 0.0 {
                        let inner_rr = (outer_rr - shadow.spread).max(0.0);
                        let mut cp = Paint::default();
                        cp.set_color_rgba8(255, 255, 255, 255);
                        cp.blend_mode = BlendMode::DestinationOut;
                        cp.anti_alias = inner_rr > 0.0;
                        if inner_rr > 0.0 {
                            if let Some(path) = rounded_rect_path(cut_x, cut_y, cut_w, cut_h, inner_rr) {
                                tmp.fill_path(&path, &cp, FillRule::Winding, Transform::identity(), None);
                            }
                        } else if let Some(rect) = Rect::from_xywh(
                            cut_x,
                            cut_y,
                            cut_w.max(0.001),
                            cut_h.max(0.001),
                        ) {
                            tmp.fill_rect(rect, &cp, Transform::identity(), None);
                        }
                    }

                    // 3. Blur.
                    let blur_r = shadow.blur.round().max(0.0) as u32;
                    crate::blur::box_blur(&mut tmp, blur_r);

                    // 4. Clip blur bleed to the outer rounded-rect shape.
                    //    DestinationIn means dst.alpha *= src.alpha, so
                    //    filling the rounded rect with opaque white
                    //    preserves alpha inside the path and zeroes it
                    //    outside.
                    if outer_rr > 0.0 {
                        let mut mp = Paint::default();
                        mp.set_color_rgba8(255, 255, 255, 255);
                        mp.blend_mode = BlendMode::DestinationIn;
                        mp.anti_alias = true;
                        // Fill the rounded rect — pixels inside stay,
                        // pixels outside get zeroed.
                        if let Some(path) = rounded_rect_path(0.0, 0.0, w, h, outer_rr) {
                            tmp.fill_path(&path, &mp, FillRule::Winding, Transform::identity(), None);
                        }
                    }

                    // 5. Blit onto the destination at the node's position.
                    let pp = PixmapPaint::default();
                    pixmap.draw_pixmap(
                        x.round() as i32,
                        y.round() as i32,
                        tmp.as_ref(),
                        &pp,
                        node_transform,
                        None,
                    );
                }
            }
        }

        // SVG — paint the entire subtree via the dedicated SVG path,
        // then skip normal child traversal (children are scene-level
        // <path>/<line>/etc. which the SVG painter handles directly).
        if let NodeKind::Svg = node.kind {
            crate::svg::paint_svg_tree(
                pixmap,
                scene,
                id,
                x,
                y,
                w,
                h,
                effective_color,
                node_transform,
            );
            return;
        }

        // Styled inline spans take precedence over plain `text`. Each
        // span paints at the running pen-x with its own color (and
        // optional background rect behind it). Wrapping isn't applied
        // to spans in v1 — callers are expected to lay out lines by
        // emitting separate text nodes (one per line for terminals /
        // editors). letter-spacing + mono advance still apply uniformly.
        if let NodeKind::Text = node.kind {
            if let Some(spans) = node.props.spans.as_ref() {
                let lh_prop = node.props.line_height;
                let letter_spacing = node.props.letter_spacing.unwrap_or(0.0);
                let is_mono = node
                    .props
                    .font_family
                    .as_deref()
                    .map(crate::text::TextEngine::family_is_mono)
                    .unwrap_or(false);
                let line_h = text_engine.resolve_line_height(effective_font_size, lh_prop);
                // Skip the whole node if its single-line band is out
                // of the scroll clip. (Spans are single-line per the
                // contract above.)
                if y + line_h >= clip_top && y <= clip_bottom {
                    let mut pen_x = x;
                    for span in spans {
                        if span.text.is_empty() { continue; }
                        let (sw, _sh) = text_engine.measure_styled_mono(
                            &span.text,
                            effective_font_size,
                            letter_spacing,
                            is_mono,
                        );
                        if let Some(bg) = span.background {
                            let a = ((bg >> 24) & 0xFF) as u8;
                            let r = ((bg >> 16) & 0xFF) as u8;
                            let g = ((bg >> 8) & 0xFF) as u8;
                            let b = (bg & 0xFF) as u8;
                            let mut bp = Paint::default();
                            bp.set_color_rgba8(r, g, b, a);
                            if let Some(rect) = Rect::from_xywh(
                                pen_x,
                                y,
                                sw.max(0.001),
                                line_h.max(0.001),
                            ) {
                                pixmap.fill_rect(rect, &bp, node_transform, None);
                            }
                        }
                        let span_color = span.color.unwrap_or(effective_color);
                        text_engine.draw_text_styled_mono(
                            pixmap,
                            &span.text,
                            pen_x,
                            y,
                            effective_font_size,
                            span_color,
                            clip_top,
                            clip_bottom,
                            letter_spacing,
                            is_mono,
                        );
                        if span.weight.unwrap_or(400) >= 500 && effective_font_size >= 14.0 {
                            let off = if effective_font_size >= 18.0 { 1.0 } else { 0.5 };
                            text_engine.draw_text_styled_mono(
                                pixmap,
                                &span.text,
                                pen_x + off,
                                y,
                                effective_font_size,
                                span_color,
                                clip_top,
                                clip_bottom,
                                letter_spacing,
                                is_mono,
                            );
                        }
                        pen_x += sw;
                    }
                }
                return;
            }
        }

        // Text — wrapped + clipped per glyph-row by the text engine.
        if let NodeKind::Text = node.kind {
            if let Some(text) = &node.props.text {
                // Paint-level wrap policy: only wrap when the user
                // explicitly set a width on the text. `width=None` means
                // "single-line, never wrap", regardless of what Taffy
                // computed for the layout box. This is the belt to the
                // suspenders — even if Taffy gives the leaf a narrower
                // box than its content (due to flex shrink quirks I
                // can't track down), the renderer will still paint the
                // full single-line text. Worst case: text overflows
                // the box rightward, which is a minor visual issue
                // compared to the broken word-wrap stacking we'd see
                // otherwise.
                let paint_max_width = if node.props.width.is_some() {
                    w
                } else {
                    0.0
                };
                // text-align: shift the paint origin so the rendered
                // glyphs sit center / right inside the box. Only fires
                // when the text fits on a single line (paint_max_width
                // == 0 OR the unwrapped measure fits) — multi-line
                // alignment would need per-line offsets in the text
                // engine, which is a larger refactor.
                let align = node.props.text_align.as_deref().unwrap_or("left");
                let lh_prop = node.props.line_height;
                let letter_spacing = node.props.letter_spacing.unwrap_or(0.0);
                let is_mono = node
                    .props
                    .font_family
                    .as_deref()
                    .map(crate::text::TextEngine::family_is_mono)
                    .unwrap_or(false);
                let mut x_off = 0.0_f32;
                if align != "left" && w > 0.0 {
                    let (tw, _th) = text_engine.measure_styled_mono(
                        text,
                        effective_font_size,
                        letter_spacing,
                        is_mono,
                    );
                    if tw < w {
                        x_off = match align {
                            "center" => (w - tw) * 0.5,
                            "right" | "end" => w - tw,
                            _ => 0.0,
                        };
                    }
                }
                text_engine.draw_text_wrapped_clipped_styled_mono(
                    pixmap,
                    text,
                    x + x_off,
                    y,
                    effective_font_size,
                    effective_color,
                    paint_max_width,
                    clip_top,
                    clip_bottom,
                    lh_prop,
                    letter_spacing,
                    is_mono,
                );
                // Faux-bold: re-rasterize the same text at a small x-offset
                // when fontWeight >= 500. Doubling the glyph strokes is the
                // cheapest way to fake a bold weight without bundling a
                // second TTF.
                //
                // Gate on font_size >= 14 so UI hierarchy is visible at
                // chat / sidebar sizes (15 px usernames, 14 px nav). The
                // +1 px offset is mildly blurry at 12 px; below that we
                // skip it. Above 18 px we offset by a full px (bolder
                // look on titles); below, by 0.5 px to reduce blur on
                // small text.
                let weight = node.props.font_weight.unwrap_or(400);
                if weight >= 500 && effective_font_size >= 14.0 {
                    let offset = if effective_font_size >= 18.0 { 1.0 } else { 0.5 };
                    text_engine.draw_text_wrapped_clipped_styled_mono(
                        pixmap,
                        text,
                        x + x_off + offset,
                        y,
                        effective_font_size,
                        effective_color,
                        paint_max_width,
                        clip_top,
                        clip_bottom,
                        lh_prop,
                        letter_spacing,
                        is_mono,
                    );
                }
                // text-decoration: paint an underline or strikethrough
                // band across the measured text width. We measure
                // single-line; multi-line decoration needs per-line
                // bands which we'd need to thread through text.rs.
                if let Some(deco) = node.props.text_decoration.as_deref() {
                    if deco != "none" && !deco.is_empty() {
                        let (tw, _th) = text_engine.measure_styled_mono(
                            text,
                            effective_font_size,
                            letter_spacing,
                            is_mono,
                        );
                        let line_thickness = (effective_font_size / 14.0).max(1.0);
                        let line_y = match deco {
                            "underline" => y + effective_font_size * 1.02,
                            "line-through" | "strikethrough" => y + effective_font_size * 0.55,
                            "overline" => y + 1.0,
                            _ => return, // unknown decoration — no-op
                        };
                        let dr = effective_color;
                        let a = ((dr >> 24) & 0xFF) as u8;
                        let r = ((dr >> 16) & 0xFF) as u8;
                        let g = ((dr >> 8) & 0xFF) as u8;
                        let b = (dr & 0xFF) as u8;
                        let mut dp = Paint::default();
                        dp.set_color_rgba8(r, g, b, a);
                        if let Some(rect) = Rect::from_xywh(
                            x + x_off,
                            line_y,
                            tw.max(0.001),
                            line_thickness,
                        ) {
                            pixmap.fill_rect(rect, &dp, node_transform, None);
                        }
                    }
                }
            }
        }

        // Input / Textarea — text + caret + selection on top of the
        // already-painted background. Uses scene::editor_visual_lines so
        // soft-wrap, paint, caret, and click hit-test all see the same
        // visual layout.
        if matches!(node.kind, NodeKind::Input | NodeKind::Textarea) {
            let pad_left = node
                .props
                .padding_left
                .or(node.props.padding_x)
                .or(node.props.padding)
                .unwrap_or(8.0);
            // For inputs, CSS defaults to vertically-centered text — not
            // top-aligned with a fixed padding. When the consumer hasn't
            // set an explicit padding-top, compute the offset that
            // centers a single line of font_size text inside the
            // node's box. For textareas (multi-line) we still need a
            // top inset so wrapped lines don't crowd the top edge.
            let is_textarea = matches!(node.kind, NodeKind::Textarea);
            let pad_top = if is_textarea {
                node.props
                    .padding_top
                    .or(node.props.padding_y)
                    .or(node.props.padding)
                    .unwrap_or(6.0)
            } else {
                // Single-line <input>: always vertically-center the full
                // line box (ascent + |descent| + line_gap, == fontdue's
                // new_line_size, == CSS "normal" line-height) inside the
                // input box, ignoring user-set padding-top. Browsers do
                // the same — declared padding-y contributes to height but
                // the text rendering re-centers. Without this override,
                // shadcn's `py-1` baked into the Input base class anchors
                // the text 4px from the top and the descent slot pushes
                // visible glyphs asymmetrically upward.
                let line_box = text_engine
                    .line_box(effective_font_size)
                    .unwrap_or(effective_font_size * 1.2);
                ((h - line_box).max(0.0)) * 0.5
            };
            let pad_right = node
                .props
                .padding_right
                .or(node.props.padding_x)
                .or(node.props.padding)
                .unwrap_or(8.0);
            let value = node.props.text.clone().unwrap_or_default();
            let placeholder = node.props.placeholder.clone().unwrap_or_default();
            let text_x = x + pad_left;
            let text_y = y + pad_top;
            // Tighter than 1.3 — Roboto already has generous internal
            // leading; 1.2 reads as "comfortable" without feeling spread
            // out (which 1.3 did at small font sizes).
            let line_h = effective_font_size * 1.2;

            let display_color = if value.is_empty() && !placeholder.is_empty() {
                0xff9b9a96
            } else {
                effective_color
            };
            let display_text = if value.is_empty() {
                placeholder
            } else {
                value.clone()
            };

            let max_width = if is_textarea {
                (w - pad_left - pad_right).max(0.0)
            } else {
                0.0
            };
            let visual_lines = scene.editor_visual_lines(
                &display_text,
                effective_font_size,
                max_width,
                text_engine,
            );
            // Same visual lines computed from the actual `value` (not
            // placeholder) for caret + selection math.
            let caret_visual_lines = scene.editor_visual_lines(
                &value,
                effective_font_size,
                max_width,
                text_engine,
            );

            // Selection background per visual line, BEFORE text.
            if scene.focused == Some(id) {
                if let Some(st) = scene.input_state(id) {
                    let sel_start = st.caret.min(st.sel_anchor).min(value.len());
                    let sel_end = st.caret.max(st.sel_anchor).min(value.len());
                    if sel_end > sel_start {
                        let mut sel_paint = tiny_skia::Paint::default();
                        sel_paint.set_color_rgba8(0x35, 0x82, 0xf2, 0x55);
                        sel_paint.anti_alias = false;
                        for (i, (line_start, line_end)) in caret_visual_lines.iter().enumerate() {
                            let s = sel_start.max(*line_start);
                            let e = sel_end.min(*line_end);
                            if e <= s {
                                continue;
                            }
                            let line_text = &value[*line_start..*line_end];
                            let pre =
                                &line_text[..(s - line_start).min(line_text.len())];
                            let in_sel = &line_text[(s - line_start).min(line_text.len())
                                ..(e - line_start).min(line_text.len())];
                            let (bw, _) = text_engine.measure(pre, effective_font_size);
                            let (sw, _) = text_engine.measure(in_sel, effective_font_size);
                            let row_y = text_y + (i as f32) * line_h;
                            if let Some(rect) = tiny_skia::Rect::from_xywh(
                                text_x + bw,
                                row_y,
                                sw.max(2.0),
                                line_h * 0.95,
                            ) {
                                pixmap.fill_rect(
                                    rect,
                                    &sel_paint,
                                    Transform::identity(),
                                    None,
                                );
                            }
                        }
                    }
                }
            }

            // Paint each visual line at its own y. Pass max_width=0 to
            // the text engine because we've already done the wrap math
            // ourselves — any further wrapping in the engine would
            // double-up and overlap rows.
            if !display_text.is_empty() {
                for (i, (s, e)) in visual_lines.iter().enumerate() {
                    let line_text = &display_text[*s..*e];
                    if line_text.is_empty() {
                        continue;
                    }
                    let row_y = text_y + (i as f32) * line_h;
                    text_engine.draw_text_wrapped_clipped(
                        pixmap,
                        line_text,
                        text_x,
                        row_y,
                        effective_font_size,
                        display_color,
                        0.0,
                        clip_top,
                        clip_bottom,
                    );
                }
            }

            // Caret — uses caret_visual_lines (the actual value, not
            // placeholder) so the caret position matches the editing
            // model even when the placeholder is what's painted.
            if scene.focused == Some(id) {
                if let Some(st) = scene.input_state(id) {
                    let caret = st.caret.min(value.len());
                    let (vidx, col) = Scene::caret_to_visual_line_col(
                        &caret_visual_lines,
                        caret,
                    );
                    let (line_start, _) = caret_visual_lines
                        .get(vidx)
                        .copied()
                        .unwrap_or((0, 0));
                    let pre_caret = &value[line_start..(line_start + col).min(value.len())];
                    let (cw, _) = text_engine.measure(pre_caret, effective_font_size);
                    let caret_x = text_x + cw;
                    let caret_y = text_y + (vidx as f32) * line_h;
                    let mut caret_paint = tiny_skia::Paint::default();
                    let (cr, cg, cb) = (
                        ((effective_color >> 16) & 0xff) as u8,
                        ((effective_color >> 8) & 0xff) as u8,
                        (effective_color & 0xff) as u8,
                    );
                    caret_paint.set_color_rgba8(cr, cg, cb, 0xff);
                    caret_paint.anti_alias = false;
                    if let Some(rect) = Rect::from_xywh(
                        caret_x,
                        caret_y,
                        1.5,
                        line_h,
                    ) {
                        pixmap.fill_rect(rect, &caret_paint, Transform::identity(), None);
                    }
                }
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

        // Children: when this node is a scrollport, narrow the clip band
        // to its visible area and translate child coordinates up by the
        // current scroll offset so out-of-view content doesn't leak.
        let (child_clip_top, child_clip_bottom, child_oy) = if node.props.overflow_y {
            (
                clip_top.max(y),
                clip_bottom.min(y + h),
                y - scene.scroll_y(id),
            )
        } else {
            (clip_top, clip_bottom, y)
        };
        // Paint children in z-index order. Ascending: lowest first
        // (painted underneath), highest last (painted on top). Within
        // the same z, declaration order wins (stable sort). When no
        // child has a non-default z-index — the common case — skip
        // the sort entirely so the cost of z-index is zero on flows
        // that don't use it.
        let needs_z_sort = node.children.iter().any(|cid| {
            scene
                .nodes
                .get(cid)
                .and_then(|n| n.props.z_index)
                .map(|z| z != 0)
                .unwrap_or(false)
        });
        let mut child_order: Vec<u32>;
        let children_slice: &[u32] = if needs_z_sort {
            child_order = node.children.clone();
            child_order.sort_by_key(|cid| {
                scene.nodes.get(cid).and_then(|n| n.props.z_index).unwrap_or(0)
            });
            &child_order[..]
        } else {
            &node.children[..]
        };
        for &cid in children_slice {
            paint_node(
                scene,
                cid,
                x,
                child_oy,
                effective_color,
                effective_font_size,
                child_clip_top,
                child_clip_bottom,
                node_transform,
                pixmap,
                text_engine,
            );
        }

        // Layout debug overlay — Chrome-DevTools-style colored outline +
        // tinted fill over every node's box, toggled by Ctrl+Space. Hue
        // is hashed from the node id (Knuth's golden-ratio multiplier)
        // so each box gets a distinct color. Painted AFTER children so
        // every box's outline stays visible above its inner content.
        if scene.debug_layout && w > 0.0 && h > 0.0 {
            let (r, g, b) = debug_color_for_id(id);
            // Tinted fill — very translucent so the painted UI is still
            // legible, but the box edges read at a glance.
            let mut fill_paint = Paint::default();
            fill_paint.set_color_rgba8(r, g, b, 0x16);
            fill_paint.anti_alias = false;
            if let Some(rect) = Rect::from_xywh(x, y, w, h) {
                pixmap.fill_rect(rect, &fill_paint, Transform::identity(), None);
            }
            // 1 px solid border on each side.
            let mut border_paint = Paint::default();
            border_paint.set_color_rgba8(r, g, b, 0xcc);
            border_paint.anti_alias = false;
            if let Some(rect) = Rect::from_xywh(x, y, w, 1.0) {
                pixmap.fill_rect(rect, &border_paint, Transform::identity(), None);
            }
            if let Some(rect) = Rect::from_xywh(x, y + h - 1.0, w, 1.0) {
                pixmap.fill_rect(rect, &border_paint, Transform::identity(), None);
            }
            if let Some(rect) = Rect::from_xywh(x, y, 1.0, h) {
                pixmap.fill_rect(rect, &border_paint, Transform::identity(), None);
            }
            if let Some(rect) = Rect::from_xywh(x + w - 1.0, y, 1.0, h) {
                pixmap.fill_rect(rect, &border_paint, Transform::identity(), None);
            }
        }

        // Scrollbar — paint after children so it sits on top. Only draw
        // when content actually overflows; otherwise the scrollport is
        // visually identical to a non-scrollable view.
        if node.props.overflow_y {
            let content_h = scene.content_height(id);
            if content_h > h && h > 0.0 {
                let scroll_y = scene.scroll_y(id);
                let max_scroll = (content_h - h).max(1.0);
                let thumb_min = 24.0_f32;
                let thumb_h = ((h * h) / content_h).max(thumb_min).min(h);
                let thumb_y = y + (scroll_y / max_scroll) * (h - thumb_h);
                let bar_w = 4.0_f32;
                let bar_x = x + w - bar_w - 4.0; // 4px gutter from right edge

                // Track (subtle, almost-invisible).
                let mut track_paint = Paint::default();
                track_paint.set_color_rgba8(0xff, 0xff, 0xff, 0x10);
                track_paint.anti_alias = true;
                if let Some(rect) = Rect::from_xywh(bar_x, y + 4.0, bar_w, (h - 8.0).max(1.0)) {
                    pixmap.fill_rect(rect, &track_paint, Transform::identity(), None);
                }

                // Thumb (more visible).
                let mut thumb_paint = Paint::default();
                thumb_paint.set_color_rgba8(0xff, 0xff, 0xff, 0x60);
                thumb_paint.anti_alias = true;
                if let Some(path) = rounded_rect_path(bar_x, thumb_y, bar_w, thumb_h, bar_w / 2.0) {
                    pixmap.fill_path(
                        &path,
                        &thumb_paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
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

    fn resolve_len_x(l: crate::scene::Len, w: f32) -> f32 {
        match l {
            crate::scene::Len::Length(v) => v,
            crate::scene::Len::Percent(p) => p / 100.0 * w,
        }
    }
    fn resolve_len_y(l: crate::scene::Len, h: f32) -> f32 {
        match l {
            crate::scene::Len::Length(v) => v,
            crate::scene::Len::Percent(p) => p / 100.0 * h,
        }
    }

    /// Paint a node's background (colour/gradient + image) into a
    /// temp pixmap, clip it to the given clip-path shape via
    /// BlendMode::DestinationIn, then blit at (box_x, box_y). Returns
    /// true when the temp pixmap was allocated and blitted; false on
    /// degenerate input. The caller skips the regular bg blocks when
    /// this returns true.
    pub(super) fn paint_clipped_background(
        pixmap: &mut Pixmap,
        cp: &crate::scene::ClipPath,
        box_x: f32,
        box_y: f32,
        w: f32,
        h: f32,
        bg_color: Option<u32>,
        bg_gradient: Option<&crate::scene::GradientDef>,
        bg_image_path: Option<&str>,
        bg_size_mode: Option<&str>,
        dest_transform: Transform,
    ) -> bool {
        if w <= 0.0 || h <= 0.0 { return false; }
        // No bg to paint → no work to do; let downstream paths handle
        // any text/children (which we don't clip in v1 anyway).
        if bg_color.is_none() && bg_gradient.is_none() && bg_image_path.is_none() {
            return false;
        }
        let iw = w.ceil() as u32;
        let ih = h.ceil() as u32;
        if iw == 0 || ih == 0 { return false; }
        let mut tmp = match Pixmap::new(iw, ih) { Some(p) => p, None => return false };

        // Background colour / gradient — painted at (0, 0, w, h) in
        // temp-pixmap coords. Border-radius isn't honoured here since
        // clip-path replaces it for our purposes.
        if let Some(g) = bg_gradient {
            use tiny_skia::{Color, GradientStop, LinearGradient, Point, RadialGradient, SpreadMode};
            let stops: Vec<GradientStop> = g.stops.iter().map(|s| {
                let a = ((s.color >> 24) & 0xFF) as u8;
                let r = ((s.color >> 16) & 0xFF) as u8;
                let gg = ((s.color >> 8) & 0xFF) as u8;
                let b = (s.color & 0xFF) as u8;
                GradientStop::new(s.offset, Color::from_rgba8(r, gg, b, a))
            }).collect();
            let shader = match &g.shape {
                crate::scene::GradientShape::Linear { angle_deg } => {
                    let rad = angle_deg.to_radians();
                    let dx = rad.sin();
                    let dy = -rad.cos();
                    let cx = w * 0.5;
                    let cy = h * 0.5;
                    let len = (w * dx.abs() + h * dy.abs()).max(0.01);
                    let half = len * 0.5;
                    let start = Point::from_xy(cx - dx * half, cy - dy * half);
                    let end = Point::from_xy(cx + dx * half, cy + dy * half);
                    LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
                }
                crate::scene::GradientShape::Radial { cx: rcx, cy: rcy } => {
                    let cx = rcx * w;
                    let cy = rcy * h;
                    let dx = (rcx.max(1.0 - rcx)) * w;
                    let dy = (rcy.max(1.0 - rcy)) * h;
                    let radius = (dx * dx + dy * dy).sqrt().max(0.01);
                    RadialGradient::new(
                        Point::from_xy(cx, cy),
                        Point::from_xy(cx, cy),
                        radius,
                        stops,
                        SpreadMode::Pad,
                        Transform::identity(),
                    )
                }
            };
            let mut bp = Paint::default();
            if let Some(sh) = shader { bp.shader = sh; }
            bp.anti_alias = true;
            if let Some(rect) = Rect::from_xywh(0.0, 0.0, w.max(0.001), h.max(0.001)) {
                tmp.fill_rect(rect, &bp, Transform::identity(), None);
            }
        } else if let Some(bg) = bg_color {
            let a = ((bg >> 24) & 0xFF) as u8;
            let r = ((bg >> 16) & 0xFF) as u8;
            let g2 = ((bg >> 8) & 0xFF) as u8;
            let b = (bg & 0xFF) as u8;
            let mut bp = Paint::default();
            bp.set_color_rgba8(r, g2, b, a);
            bp.anti_alias = false;
            if let Some(rect) = Rect::from_xywh(0.0, 0.0, w.max(0.001), h.max(0.001)) {
                tmp.fill_rect(rect, &bp, Transform::identity(), None);
            }
        }

        // Background image — scaled per cover/stretch, drawn at (0, 0)
        // in temp coords. URL loading flows through get_image like the
        // non-clipped path.
        if let Some(bg_path) = bg_image_path {
            if let Some(img) = get_image(bg_path) {
                if img.width() > 0 && img.height() > 0 {
                    let i_w = img.width() as f32;
                    let i_h = img.height() as f32;
                    let mode = bg_size_mode.unwrap_or("cover");
                    let (sx, sy, ox, oy) = if mode == "stretch" {
                        (w / i_w, h / i_h, 0.0_f32, 0.0_f32)
                    } else {
                        let s = (w / i_w).max(h / i_h);
                        let dw = i_w * s;
                        let dh = i_h * s;
                        (s, s, (w - dw) * 0.5, (h - dh) * 0.5)
                    };
                    let img_transform = Transform::from_scale(sx, sy).post_translate(ox, oy);
                    let mut pp = PixmapPaint::default();
                    pp.quality = tiny_skia::FilterQuality::Bilinear;
                    tmp.draw_pixmap(0, 0, img.as_ref(), &pp, img_transform, None);
                }
            }
        }

        // Apply the clip — DestinationIn with the shape filled white
        // keeps alpha where the path is and zeroes it elsewhere.
        if let Some(path) = build_clip_path(cp, w, h) {
            use tiny_skia::BlendMode;
            let mut cpaint = Paint::default();
            cpaint.set_color_rgba8(255, 255, 255, 255);
            cpaint.blend_mode = BlendMode::DestinationIn;
            cpaint.anti_alias = true;
            tmp.fill_path(&path, &cpaint, FillRule::Winding, Transform::identity(), None);
        } else {
            // Couldn't build the clip path (degenerate input) — bail
            // and let the regular bg pass handle it.
            return false;
        }

        // Blit to dest. Transform composes with the node's own CSS
        // transform so a rotated/scaled clipped view stays consistent.
        let pp = PixmapPaint::default();
        let blit_transform = dest_transform;
        pixmap.draw_pixmap(
            box_x.round() as i32,
            box_y.round() as i32,
            tmp.as_ref(),
            &pp,
            blit_transform,
            None,
        );
        true
    }

    /// Build a tiny-skia Path for a CSS clip-path, relative to box
    /// origin (0, 0) and sized to (w, h). The caller positions the
    /// resulting path via the destination transform.
    pub(super) fn build_clip_path(
        cp: &crate::scene::ClipPath,
        w: f32,
        h: f32,
    ) -> Option<tiny_skia::Path> {
        use crate::scene::ClipPath;
        let mut pb = PathBuilder::new();
        match cp {
            ClipPath::Inset { top, right, bottom, left, radius } => {
                let t = resolve_len_y(*top, h);
                let r = resolve_len_x(*right, w);
                let b = resolve_len_y(*bottom, h);
                let l = resolve_len_x(*left, w);
                let rect_x = l;
                let rect_y = t;
                let rect_w = (w - l - r).max(0.0);
                let rect_h = (h - t - b).max(0.0);
                let rr = resolve_len_x(*radius, w.min(h)).max(0.0);
                if rect_w <= 0.0 || rect_h <= 0.0 { return None; }
                return rounded_rect_path(rect_x, rect_y, rect_w, rect_h, rr);
            }
            ClipPath::Circle { cx, cy, r } => {
                let cxp = resolve_len_x(*cx, w);
                let cyp = resolve_len_y(*cy, h);
                // CSS spec: circle's `r` % is relative to
                // sqrt(w² + h²) / sqrt(2). We approximate with the
                // shorter side which matches the common avatar use
                // case (square box → identical to the spec).
                let rp = resolve_len_x(*r, w.min(h));
                if rp <= 0.0 { return None; }
                // Approximate circle with four cubic Béziers.
                let k = rp * 0.5522847498307936;
                pb.move_to(cxp - rp, cyp);
                pb.cubic_to(cxp - rp, cyp - k, cxp - k, cyp - rp, cxp, cyp - rp);
                pb.cubic_to(cxp + k, cyp - rp, cxp + rp, cyp - k, cxp + rp, cyp);
                pb.cubic_to(cxp + rp, cyp + k, cxp + k, cyp + rp, cxp, cyp + rp);
                pb.cubic_to(cxp - k, cyp + rp, cxp - rp, cyp + k, cxp - rp, cyp);
                pb.close();
            }
            ClipPath::Ellipse { cx, cy, rx, ry } => {
                let cxp = resolve_len_x(*cx, w);
                let cyp = resolve_len_y(*cy, h);
                let rxp = resolve_len_x(*rx, w);
                let ryp = resolve_len_y(*ry, h);
                if rxp <= 0.0 || ryp <= 0.0 { return None; }
                let kx = rxp * 0.5522847498307936;
                let ky = ryp * 0.5522847498307936;
                pb.move_to(cxp - rxp, cyp);
                pb.cubic_to(cxp - rxp, cyp - ky, cxp - kx, cyp - ryp, cxp, cyp - ryp);
                pb.cubic_to(cxp + kx, cyp - ryp, cxp + rxp, cyp - ky, cxp + rxp, cyp);
                pb.cubic_to(cxp + rxp, cyp + ky, cxp + kx, cyp + ryp, cxp, cyp + ryp);
                pb.cubic_to(cxp - kx, cyp + ryp, cxp - rxp, cyp + ky, cxp - rxp, cyp);
                pb.close();
            }
            ClipPath::Polygon(points) => {
                if points.len() < 3 { return None; }
                let (fx, fy) = points[0];
                pb.move_to(resolve_len_x(fx, w), resolve_len_y(fy, h));
                for (px, py) in points.iter().skip(1) {
                    pb.line_to(resolve_len_x(*px, w), resolve_len_y(*py, h));
                }
                pb.close();
            }
        }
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
    text_engine: Rc<RefCell<text::TextEngine>>,
) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let global = ctx.globals();

        // console.log — emits to stderr when CARBON_MINI_TIMING=1, no-op otherwise.
        // Phase 1.5δ kept this routed through stderr so debug breadcrumbs can
        // surface during the GPU integration smoke test without changing the
        // public API. Apps that always-log via console.log still pay zero in
        // production runs. Accepts any rquickjs Value (number/object/etc.)
        // and best-effort stringifies it so we don't throw on `console.log(x, y)`.
        // Format one rquickjs value the way `console.log` would. Used
        // for every level (log/info/warn/error/debug) so output stays
        // consistent. Best-effort: complex objects render as
        // [object] — apps wanting full structured logging can call
        // JSON.stringify() themselves.
        fn fmt_log_args(args: &[rquickjs::Value<'_>]) -> String {
            let mut buf = String::new();
            for (i, a) in args.iter().enumerate() {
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
                if let Some(obj) = a.as_object() {
                    // Error-shaped: print message + (truncated) stack.
                    let name: Option<String> = obj.get("name").ok();
                    let msg: Option<String> = obj.get("message").ok();
                    let stack: Option<String> = obj.get("stack").ok();
                    if msg.is_some() || stack.is_some() {
                        if let (Some(n), Some(m)) = (&name, &msg) {
                            buf.push_str(&format!("{n}: {m}"));
                        } else if let Some(m) = &msg {
                            buf.push_str(m);
                        }
                        if let Some(s) = &stack {
                            // Truncate stack to first ~5 frames so
                            // pages of stack don't drown out following
                            // log lines.
                            let truncated: String = s
                                .lines()
                                .take(6)
                                .collect::<Vec<_>>()
                                .join("\n");
                            buf.push('\n');
                            buf.push_str(&truncated);
                        }
                        continue;
                    }
                    // Plain object: ask JS to JSON.stringify it.
                    let ctx = obj.ctx();
                    // We have to be careful — stringify itself can throw on
                    // cycles. Fall back to "[object]" on failure.
                    let json_obj = ctx.globals().get::<_, rquickjs::Object>("JSON").ok();
                    if let Some(json) = json_obj {
                        let stringify: Option<rquickjs::Function> = json.get("stringify").ok();
                        if let Some(f) = stringify {
                            if let Ok(s) = f.call::<_, String>((obj.clone(),)) {
                                if !s.is_empty() {
                                    buf.push_str(&s);
                                    continue;
                                }
                            }
                        }
                    }
                }
                buf.push_str("[object]");
            }
            buf
        }
        // console.log always prints to stderr now — apps need to see
        // their own diagnostics during early bring-up. Previous gate
        // behind CARBON_MINI_TIMING was a debugging-only choice that
        // hid critical errors.
        let console_log = Function::new(ctx.clone(), |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
            eprintln!("[js] {}", fmt_log_args(&args.0));
        })
            .map_err(|e| anyhow!("console.log: {e}"))?;
        let console_info = Function::new(ctx.clone(), |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
            eprintln!("[js info] {}", fmt_log_args(&args.0));
        })
            .map_err(|e| anyhow!("console.info: {e}"))?;
        let console_warn = Function::new(ctx.clone(), |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
            eprintln!("[js warn] {}", fmt_log_args(&args.0));
        })
            .map_err(|e| anyhow!("console.warn: {e}"))?;
        let console_error = Function::new(ctx.clone(), |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
            eprintln!("[js error] {}", fmt_log_args(&args.0));
        })
            .map_err(|e| anyhow!("console.error: {e}"))?;
        let console_debug = Function::new(ctx.clone(), |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
            if std::env::var_os("CARBON_MINI_DEBUG").is_some() {
                eprintln!("[js debug] {}", fmt_log_args(&args.0));
            }
        })
            .map_err(|e| anyhow!("console.debug: {e}"))?;
        let console = rquickjs::Object::new(ctx.clone()).map_err(|e| anyhow!("console: {e}"))?;
        console
            .set("log", console_log)
            .map_err(|e| anyhow!("console set: {e}"))?;
        console.set("info", console_info).map_err(|e| anyhow!("console.info set: {e}"))?;
        console.set("warn", console_warn).map_err(|e| anyhow!("console.warn set: {e}"))?;
        console.set("error", console_error).map_err(|e| anyhow!("console.error set: {e}"))?;
        console.set("debug", console_debug).map_err(|e| anyhow!("console.debug set: {e}"))?;
        // Stubs for non-essential methods that some libraries reach
        // for; avoids "console.X is not a function" crashes.
        let noop = Function::new(ctx.clone(), || () ).map_err(|e| anyhow!("noop: {e}"))?;
        for m in &["trace", "table", "dir", "group", "groupEnd", "groupCollapsed", "time", "timeEnd", "timeLog", "assert", "count", "countReset", "clear"] {
            let _ = console.set(*m, noop.clone());
        }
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

        // __cm_reset_paint_props(id) — drop every paint-related prop on
        // a node back to defaults so the next set_prop pass sees a
        // clean slate. The reconciler calls this in commitUpdate before
        // re-applying className-resolved styles, fixing the bug where
        // state-variant styles (e.g. `data-active:bg-X`) from a stale
        // state would linger when the state transitioned away.
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.reset_paint_props(id as u32);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("reset_paint_props: {e}"))?;
            global
                .set("__cm_reset_paint_props", f)
                .map_err(|e| anyhow!("set __cm_reset_paint_props: {e}"))?;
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

        // __cm_set_scroll_y(id, y) — programmatic scroll. Sets the
        // node's vertical scroll offset (clamped to its valid range)
        // and requests a paint. Used by the terminal pane to snap the
        // viewport to the bottom whenever new output arrives, so the
        // user sees the live tail without having to scroll manually
        // — and mouse-wheel-up still works to read scrollback because
        // the renderer's wheel handler writes to the same `scroll_y`.
        //
        // Pass `Number.POSITIVE_INFINITY` (or any huge number) to
        // scroll to the bottom; the setter clamps to
        // (content_height - viewport_height).
        //
        // IMPORTANT: triggers a synchronous compute_layout FIRST so the
        // clamp uses the up-to-date content height. Callers that just
        // mutated text via __cm_set_text expect the new content height
        // to be reflected — without this layout pass, the clamp uses
        // the stale "max scroll" from the previous frame and the snap
        // doesn't reach the new bottom.
        {
            let scene = scene.clone();
            let text_engine = text_engine.clone();
            let proxy = proxy.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64, y: f64| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    let (w, h) = HOST_WINDOW_SIZE
                        .lock()
                        .map(|m| *m)
                        .unwrap_or((1280.0, 800.0));
                    s.compute_layout(w, h, &mut text_engine.borrow_mut());
                    let _ = s.set_scroll_y(id as u32, y as f32);
                    s.repaint_dirty = true;
                    let _ = proxy.send_event(UserEvent::RequestPaint);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("set_scroll_y: {e}"))?;
            global
                .set("__cm_set_scroll_y", f)
                .map_err(|e| anyhow!("set __cm_set_scroll_y: {e}"))?;
        }

        // __cm_load_font(path) → boolean (true on success).
        // Registers a font into the text engine's fallback stack. The
        // newly-loaded font is preferred over already-loaded ones for
        // any glyph it provides; the embedded Roboto-Latin subset stays
        // as the final backstop. After loading, invalidates the per-
        // node cached layouts (Taffy needs to re-measure) and triggers
        // a repaint.
        //
        // Pair this with __cm_load_font_bytes(name, base64) for app-bundled
        // fonts that don't live at a fs-resolvable path.
        {
            let text_engine = text_engine.clone();
            let scene = scene.clone();
            let proxy = proxy.clone();
            let f = Function::new(
                ctx.clone(),
                move |path: String| -> Result<bool, rquickjs::Error> {
                    let mut te = text_engine.borrow_mut();
                    let ok = te.load_font_path(std::path::Path::new(&path));
                    if ok {
                        // Font change invalidates every previously
                        // computed glyph cache key implicitly (new fonts
                        // get new font_idx) but the LAYOUT cached on
                        // each node measured glyph widths assuming the
                        // old stack — so mark the scene dirty so the
                        // next paint runs a fresh compute_layout.
                        scene.lock().unwrap().dirty = true;
                        let _ = proxy.send_event(UserEvent::RequestPaint);
                    }
                    Ok(ok)
                },
            )
            .map_err(|e| anyhow!("load_font: {e}"))?;
            global
                .set("__cm_load_font", f)
                .map_err(|e| anyhow!("set __cm_load_font: {e}"))?;
        }

        // __cm_load_font_bytes(base64_bytes) → boolean.
        // Same as __cm_load_font but accepts raw base64-encoded TTF/OTF
        // bytes. Use when the font is bundled as an asset and you don't
        // want to write it to disk first.
        {
            let text_engine = text_engine.clone();
            let scene = scene.clone();
            let proxy = proxy.clone();
            let f = Function::new(
                ctx.clone(),
                move |b64: String| -> Result<bool, rquickjs::Error> {
                    use base64::engine::Engine as _;
                    let bytes = match base64::engine::general_purpose::STANDARD.decode(b64.as_bytes()) {
                        Ok(b) => b,
                        Err(_) => return Ok(false),
                    };
                    let mut te = text_engine.borrow_mut();
                    let ok = te.load_font_bytes(bytes);
                    if ok {
                        scene.lock().unwrap().dirty = true;
                        let _ = proxy.send_event(UserEvent::RequestPaint);
                    }
                    Ok(ok)
                },
            )
            .map_err(|e| anyhow!("load_font_bytes: {e}"))?;
            global
                .set("__cm_load_font_bytes", f)
                .map_err(|e| anyhow!("set __cm_load_font_bytes: {e}"))?;
        }

        // __cm_layout_box(id) → "x,y,w,h" (or empty if unknown).
        // Triggers a synchronous layout pass against the last known
        // window dimensions, then reads the node's absolute box from
        // taffy. DOM-shim's CarbonElement.getBoundingClientRect /
        // .offsetWidth / .clientHeight all route here so libraries
        // like react-resizable-panels (which measure their container
        // every render) get real values instead of zeros.
        //
        // Stringified return so we don't pay a JS-object alloc per
        // call; the shim parses the four-number string back.
        {
            let scene = scene.clone();
            let text_engine = text_engine.clone();
            let f = Function::new(ctx.clone(), move |id: u32| -> String {
                let mut s = scene.lock().unwrap();
                // Use last known window size — host_app keeps it in sync
                // on every WindowEvent::Resized. Fall back to a sane
                // default so callers querying before the first paint
                // still get nonzero numbers.
                let (w, h) = HOST_WINDOW_SIZE
                    .lock()
                    .map(|m| *m)
                    .unwrap_or((1280.0, 800.0));
                s.compute_layout(w, h, &mut text_engine.borrow_mut());
                match s.absolute_box(id) {
                    Some((x, y, w, h)) => format!("{},{},{},{}", x, y, w, h),
                    None => String::new(),
                }
            })
            .map_err(|e| anyhow!("layout_box: {e}"))?;
            global
                .set("__cm_layout_box", f)
                .map_err(|e| anyhow!("set __cm_layout_box: {e}"))?;
        }

        // __cm_dump_tree() — DEBUG: print every node's id, tag, computed
        // box, parent, and a few key style props to stderr. Used during
        // bring-up to see why some elements render blank.
        {
            let scene = scene.clone();
            let text_engine = text_engine.clone();
            let f = Function::new(ctx.clone(), move || -> String {
                let mut s = scene.lock().unwrap();
                let (w, h) = HOST_WINDOW_SIZE
                    .lock()
                    .map(|m| *m)
                    .unwrap_or((1280.0, 800.0));
                s.compute_layout(w, h, &mut text_engine.borrow_mut());
                let mut out = String::new();
                fn walk(s: &crate::scene::Scene, id: u32, depth: usize, out: &mut String) {
                    let Some(n) = s.nodes.get(&id) else { return; };
                    let box_str = n.computed_layout
                        .map(|l| format!("box=({:.0},{:.0}) {:.0}x{:.0}", l.location.x, l.location.y, l.size.width, l.size.height))
                        .unwrap_or_else(|| "box=NONE".to_string());
                    let bg = n.props.background.map(|c| format!(" bg=#{:08x}", c)).unwrap_or_default();
                    let drag = if n.props.drag_region { " drag-region=true".to_string() } else { String::new() };
                    let h_prop = String::new();
                    let w_prop = String::new();
                    let text = n.props.text.as_ref().map(|t| format!(" text={:?}", t.chars().take(40).collect::<String>())).unwrap_or_default();
                    out.push_str(&format!("{}id={} tag={} {}{}{}{}{}{}\n", " ".repeat(depth*2), id, n.tag, box_str, bg, text, drag, h_prop, w_prop));
                    for &c in &n.children {
                        walk(s, c, depth + 1, out);
                    }
                }
                walk(&s, s.root, 0, &mut out);
                out
            })
            .map_err(|e| anyhow!("dump_tree: {e}"))?;
            global
                .set("__cm_dump_tree", f)
                .map_err(|e| anyhow!("set __cm_dump_tree: {e}"))?;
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

/// Initial window dimensions in logical pixels. Reads `[window]` from
/// carbon.toml; otherwise returns sensible desktop-app defaults (1100×720).
/// Always returns positive values — never zero or negative.
fn read_window_size(project_dir: &PathBuf) -> (f64, f64) {
    let cfg = read_window_cfg(project_dir);
    (cfg.0, cfg.1)
}

/// Returns (width, height, decorated). `decorated = false` lets the React
/// shell render its own title bar / window controls — terax-style apps
/// expect this because their layout starts at viewport y=0.
fn read_window_cfg(project_dir: &PathBuf) -> (f64, f64, bool) {
    let default = (1100.0_f64, 720.0_f64, true);
    let path = project_dir.join("carbon.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return default,
    };
    #[derive(serde::Deserialize, Default)]
    struct WinSection {
        width: Option<f64>,
        height: Option<f64>,
        decorated: Option<bool>,
    }
    #[derive(serde::Deserialize, Default)]
    struct LocalCfg {
        #[serde(default)]
        window: WinSection,
    }
    let cfg: LocalCfg = toml::from_str(&text).unwrap_or_default();
    let w = cfg.window.width.unwrap_or(default.0).max(320.0);
    let h = cfg.window.height.unwrap_or(default.1).max(240.0);
    let decorated = cfg.window.decorated.unwrap_or(default.2);
    (w, h, decorated)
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
