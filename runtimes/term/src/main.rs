// carbon-term — terminal/CLI runtime.
//
// Pipeline:
//   stdin (raw mode) → crossterm event read → channel → JS dispatch
//                                                            ↓
//   bundle.qbc.zst → lz4 → QuickJS bytecode → rquickjs context → host imports
//                                                            ↓
//   Solid universal renderer fires:
//     <Box>    → TermNode { kind: Box,    style }
//     <Text>   → TermNode { kind: Text,   content }
//     ...
//                                                            ↓
//   Taffy layout → Painter (cell buffer) → ANSI escape sequences → stdout

use anyhow::{anyhow, Context, Result};
use crossterm::{
    cursor, event::EnableBracketedPaste, execute, terminal,
};
use rquickjs::context::intrinsic;
use rquickjs::{Context as JsContext, Function, Runtime as JsRuntime};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod scene;
mod input;

use scene::{Scene, TermProps};

/// Emit a parseable timing line on stderr for the bench harness to grep.
/// Only enabled when CARBON_TERM_TIMING=1.
fn timing_log(phase: &str, since: Instant) {
    if std::env::var_os("CARBON_TERM_TIMING").is_some() {
        let ms = since.elapsed().as_secs_f64() * 1000.0;
        eprintln!("[carbon-term-timing] phase={phase} elapsed_ms={ms:.2}");
    }
}

/// Compile a JS bundle to QuickJS bytecode + lz4. Same on-disk format as
/// carbon-mini so the CLI's bytecode pipeline is shared.
///
/// Usage: carbon-term.exe --compile-bundle <input.js> <output.qbc.zst>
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
        let mut compressed = (bytes.len() as u32).to_le_bytes().to_vec();
        compressed.extend_from_slice(&lz4_flex::compress(&bytes));
        std::fs::write(output, &compressed).with_context(|| format!("write {output}"))?;
        eprintln!(
            "[carbon-term] compiled {} ({} B JS) -> {} ({} B .qbc.zst)",
            input,
            src.len(),
            output,
            compressed.len()
        );
        Ok(())
    })?;
    Ok(())
}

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

fn install_hardcoded_scene(scene: &Arc<Mutex<Scene>>) {
    let mut s = scene.lock().unwrap();
    let mut p = TermProps::default();
    p.flex_direction = Some("column".into());
    p.padding = Some(1.0);
    p.border_style = Some("round".into());
    s.create_node(1, "Box", p);
    s.set_root(1);
    let mut t1 = TermProps::default();
    t1.text = Some("carbon-term hardcoded scene (no JS)".into());
    t1.color = Some("cyan".into());
    s.create_node(2, "Text", t1);
    s.insert_node(1, 2, None);
    let mut t2 = TermProps::default();
    t2.text = Some("Press Ctrl+C to quit.".into());
    t2.dim_color = true;
    s.create_node(3, "Text", t2);
    s.insert_node(1, 3, None);
}

/// Restore the terminal back to its pre-runtime state. Idempotent — safe
/// to call from a panic hook + the normal exit path.
fn cleanup_terminal() {
    let mut stdout = io::stdout();
    let _ = execute!(
        stdout,
        terminal::LeaveAlternateScreen,
        cursor::Show,
        crossterm::style::ResetColor
    );
    let _ = terminal::disable_raw_mode();
}

fn main() -> Result<()> {
    let t0 = Instant::now();

    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 4 && args[1] == "--compile-bundle" {
        return compile_bundle(&args[2], &args[3]);
    }

    let mut dev_mode = false;
    let mut positional: Option<PathBuf> = None;
    for a in args.iter().skip(1) {
        if a == "--dev" {
            dev_mode = true;
        } else if !a.starts_with("--") && positional.is_none() {
            positional = Some(PathBuf::from(a));
        }
    }
    let project_dir = positional.unwrap_or_else(|| std::env::current_dir().unwrap());
    let project_dir = project_dir
        .canonicalize()
        .with_context(|| format!("project dir {}", project_dir.display()))?;

    let bundle_candidates = [
        project_dir.join("dist/bundle.qbc.zst"),
        project_dir.join("dist/bundle.qbc"),
        project_dir.join("dist/bundle.js"),
        project_dir.join("bundle.qbc.zst"),
        project_dir.join("bundle.qbc"),
        project_dir.join("bundle.js"),
    ];
    let bundle_path = bundle_candidates.iter().find(|p| p.exists()).cloned();
    timing_log("args_resolved", t0);

    // Install panic hook BEFORE entering raw mode so we always restore
    // the terminal even on JS-side errors.
    std::panic::set_hook(Box::new(|info| {
        cleanup_terminal();
        eprintln!("\ncarbon-term panicked: {info}");
    }));

    // Enter raw mode + alt screen. The user app runs on a fresh
    // canvas, returning to the user's shell on exit.
    terminal::enable_raw_mode().context("enable_raw_mode")?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        terminal::EnterAlternateScreen,
        cursor::Hide,
        EnableBracketedPaste
    )
    .context("enter alt screen")?;

    // Initial terminal size.
    let (mut cols, mut rows) = terminal::size().unwrap_or((80, 24));
    timing_log("terminal_ready", t0);

    let scene = Arc::new(Mutex::new(Scene::new()));
    let needs_paint = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let want_exit = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let js_rt = JsRuntime::new().map_err(|e| anyhow!("js runtime: {e}"))?;
    js_rt.set_gc_threshold(64 * 1024);
    js_rt.set_memory_limit(16 * 1024 * 1024);
    let js_ctx = JsContext::builder()
        .with::<intrinsic::Eval>()
        .with::<intrinsic::RegExp>()
        .with::<intrinsic::Json>()
        .with::<intrinsic::MapSet>()
        .with::<intrinsic::TypedArrays>()
        .build(&js_rt)
        .map_err(|e| anyhow!("js ctx: {e}"))?;
    timing_log("js_runtime_ready", t0);

    register_host_imports(
        &js_ctx,
        scene.clone(),
        needs_paint.clone(),
        want_exit.clone(),
        cols,
        rows,
    )?;
    timing_log("host_imports_registered", t0);

    if let Some(path) = &bundle_path {
        if let Err(e) = load_and_eval_bundle(&js_ctx, path) {
            eprintln!("[carbon-term] bundle load failed: {e:#}");
            install_hardcoded_scene(&scene);
        }
        timing_log("bundle_evaluated", t0);
    } else {
        install_hardcoded_scene(&scene);
        timing_log("hardcoded_scene_installed", t0);
    }

    // Spawn input + (if --dev) bundle watcher.
    let input_rx = input::spawn();

    // --dev: poll bundle mtime/size and signal reload via a flag.
    let reload_pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if dev_mode {
        if let Some(path) = bundle_path.clone() {
            let flag = reload_pending.clone();
            std::thread::spawn(move || {
                const POLL_MS: u64 = 100;
                const STABLE_MS: u64 = 80;
                let initial_meta = std::fs::metadata(&path);
                let mut last_mtime = initial_meta.as_ref().ok().and_then(|m| m.modified().ok());
                let mut last_size: u64 = initial_meta.map(|m| m.len()).unwrap_or(0);
                loop {
                    std::thread::sleep(Duration::from_millis(POLL_MS));
                    let meta = match std::fs::metadata(&path) {
                        Ok(m) => m,
                        Err(_) => continue,
                    };
                    let cur_mtime = meta.modified().ok();
                    let cur_size = meta.len();
                    if cur_mtime == last_mtime && cur_size == last_size {
                        continue;
                    }
                    let mut prev_mtime = cur_mtime;
                    let mut prev_size = cur_size;
                    loop {
                        std::thread::sleep(Duration::from_millis(STABLE_MS));
                        let m2 = match std::fs::metadata(&path) {
                            Ok(m) => m,
                            Err(_) => break,
                        };
                        let m2_mtime = m2.modified().ok();
                        let m2_size = m2.len();
                        if m2_mtime == prev_mtime && m2_size == prev_size {
                            last_mtime = m2_mtime;
                            last_size = m2_size;
                            flag.store(true, std::sync::atomic::Ordering::SeqCst);
                            break;
                        }
                        prev_mtime = m2_mtime;
                        prev_size = m2_size;
                    }
                }
            });
        }
    }

    // First paint.
    paint_frame(&scene, cols, rows);
    timing_log("first_paint", t0);
    if std::env::var_os("CARBON_TERM_TIMING").is_some() {
        eprintln!("[carbon-term-timing] phase=ready elapsed_ms={:.2}",
            t0.elapsed().as_secs_f64() * 1000.0);
    }

    // Main loop. We drain input messages, poll the reload flag, and
    // repaint when JS has flagged a paint request (or on resize).
    let mut last_paint = Instant::now();
    loop {
        if want_exit.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        // Drain all pending input events without blocking.
        let mut got_anything = false;
        while let Ok(msg) = input_rx.try_recv() {
            got_anything = true;
            match msg {
                input::InputMsg::Key(k) => {
                    // Hard-baked exit: Ctrl+C always quits cleanly.
                    if k.ctrl && (k.input == "c" || k.input == "C") {
                        want_exit.store(true, std::sync::atomic::Ordering::SeqCst);
                        break;
                    }
                    let json = serde_json::to_string(&k).unwrap_or_else(|_| "{}".into());
                    let script = format!(
                        "globalThis.__ct_dispatch_input && globalThis.__ct_dispatch_input({});",
                        json
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes())
                            .map_err(|e| anyhow!("dispatch input: {e}"))?;
                        Ok(())
                    });
                }
                input::InputMsg::Resize { cols: c, rows: r } => {
                    cols = c;
                    rows = r;
                    let script = format!(
                        "globalThis.__ct_dispatch_resize && globalThis.__ct_dispatch_resize({},{});",
                        c, r
                    );
                    let _ = js_ctx.with(|ctx| -> Result<()> {
                        ctx.eval::<(), _>(script.as_bytes()).ok();
                        Ok(())
                    });
                    needs_paint.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
        }

        // Check for HMR reload.
        if reload_pending.swap(false, std::sync::atomic::Ordering::SeqCst) {
            let t_reload = Instant::now();
            let _ = js_ctx.with(|ctx| -> Result<()> {
                ctx.eval::<(), _>(
                    "globalThis.__ct_hmr_reset && globalThis.__ct_hmr_reset();".as_bytes(),
                )
                .ok();
                Ok(())
            });
            {
                let mut s = scene.lock().unwrap();
                s.reset_for_hmr();
            }
            if let Some(path) = &bundle_path {
                match load_and_eval_bundle(&js_ctx, path) {
                    Ok(()) => {
                        let ms = t_reload.elapsed().as_secs_f64() * 1000.0;
                        eprintln!("[carbon-term-hmr] reloaded in {ms:.1} ms");
                    }
                    Err(e) => {
                        eprintln!("[carbon-term-hmr] reload FAILED: {e:#}");
                    }
                }
            }
            needs_paint.store(true, std::sync::atomic::Ordering::SeqCst);
        }

        // Repaint if needed (with a tiny coalesce window so a burst of
        // signal updates -> single frame).
        if needs_paint.load(std::sync::atomic::Ordering::SeqCst) {
            let since = last_paint.elapsed();
            if since < Duration::from_millis(8) {
                std::thread::sleep(Duration::from_millis(8) - since);
            }
            needs_paint.store(false, std::sync::atomic::Ordering::SeqCst);
            paint_frame(&scene, cols, rows);
            last_paint = Instant::now();
        }

        // Idle: tiny sleep keeps CPU near zero. We're event-driven; no
        // animation loop unless someone explicitly schedules one.
        if !got_anything {
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    cleanup_terminal();
    Ok(())
}

fn paint_frame(scene: &Arc<Mutex<Scene>>, cols: u16, rows: u16) {
    let mut s = scene.lock().unwrap();
    s.compute_layout(cols as f32, rows as f32);
    let ansi = scene::paint_to_ansi(&s, cols, rows);
    drop(s);
    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(ansi.as_bytes());
    let _ = stdout.flush();
}

fn register_host_imports(
    js_ctx: &JsContext,
    scene: Arc<Mutex<Scene>>,
    needs_paint: Arc<std::sync::atomic::AtomicBool>,
    want_exit: Arc<std::sync::atomic::AtomicBool>,
    cols: u16,
    rows: u16,
) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let global = ctx.globals();

        // console.log → stderr (so it doesn't trash the alt screen).
        let console_log = Function::new(
            ctx.clone(),
            |args: rquickjs::function::Rest<rquickjs::Value>| -> () {
                if std::env::var_os("CARBON_TERM_QUIET").is_some() {
                    return;
                }
                let mut buf = String::new();
                for (i, a) in args.0.iter().enumerate() {
                    if i > 0 {
                        buf.push(' ');
                    }
                    if let Some(s) = a.as_string() {
                        if let Ok(s) = s.to_string() {
                            buf.push_str(&s);
                            continue;
                        }
                    }
                    if let Some(n) = a.as_number() {
                        buf.push_str(&n.to_string());
                        continue;
                    }
                    if let Some(b) = a.as_bool() {
                        buf.push_str(&b.to_string());
                        continue;
                    }
                    if a.is_null() {
                        buf.push_str("null");
                        continue;
                    }
                    if a.is_undefined() {
                        buf.push_str("undefined");
                        continue;
                    }
                    buf.push_str("[object]");
                }
                eprintln!("[carbon-term-js] {buf}");
            },
        )
        .map_err(|e| anyhow!("console.log: {e}"))?;
        let console = rquickjs::Object::new(ctx.clone()).map_err(|e| anyhow!("console: {e}"))?;
        console
            .set("log", console_log.clone())
            .map_err(|e| anyhow!("console.log set: {e}"))?;
        console
            .set("error", console_log.clone())
            .map_err(|e| anyhow!("console.error set: {e}"))?;
        console
            .set("warn", console_log.clone())
            .map_err(|e| anyhow!("console.warn set: {e}"))?;
        console
            .set("info", console_log)
            .map_err(|e| anyhow!("console.info set: {e}"))?;
        global
            .set("console", console)
            .map_err(|e| anyhow!("set console: {e}"))?;

        // ── Scene-graph host imports ─────────────────────────────────────
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64, tag: String, props_json: String| -> Result<(), rquickjs::Error> {
                    let props: TermProps =
                        serde_json::from_str(&props_json).unwrap_or_default();
                    let mut s = scene.lock().unwrap();
                    s.create_node(id as u32, &tag, props);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("create_node: {e}"))?;
            global
                .set("__ct_create_node", f)
                .map_err(|e| anyhow!("set __ct_create_node: {e}"))?;
        }
        {
            // Inline-text fast path: "createTextNode('hello')" maps here.
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64, text: String| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.create_inline_text(id as u32, text);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("create_inline_text: {e}"))?;
            global
                .set("__ct_create_inline_text", f)
                .map_err(|e| anyhow!("set __ct_create_inline_text: {e}"))?;
        }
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
                .set("__ct_set_text", f)
                .map_err(|e| anyhow!("set __ct_set_text: {e}"))?;
        }
        {
            let scene = scene.clone();
            let f = Function::new(
                ctx.clone(),
                move |id: i64, key: String, value_json: String| -> Result<(), rquickjs::Error> {
                    let mut s = scene.lock().unwrap();
                    s.set_prop(id as u32, &key, &value_json);
                    Ok(())
                },
            )
            .map_err(|e| anyhow!("set_prop: {e}"))?;
            global
                .set("__ct_set_prop", f)
                .map_err(|e| anyhow!("set __ct_set_prop: {e}"))?;
        }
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
                .set("__ct_insert_node", f)
                .map_err(|e| anyhow!("set __ct_insert_node: {e}"))?;
        }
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
                .set("__ct_remove_node", f)
                .map_err(|e| anyhow!("set __ct_remove_node: {e}"))?;
        }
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
                .set("__ct_set_root", f)
                .map_err(|e| anyhow!("set __ct_set_root: {e}"))?;
        }
        {
            let np = needs_paint.clone();
            let f = Function::new(ctx.clone(), move || -> Result<(), rquickjs::Error> {
                np.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            })
            .map_err(|e| anyhow!("request_paint: {e}"))?;
            global
                .set("__ct_request_paint", f)
                .map_err(|e| anyhow!("set __ct_request_paint: {e}"))?;
        }
        {
            // useApp().exit() → flag main loop to break.
            let we = want_exit.clone();
            let f = Function::new(ctx.clone(), move || -> Result<(), rquickjs::Error> {
                we.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            })
            .map_err(|e| anyhow!("exit: {e}"))?;
            global
                .set("__ct_exit", f)
                .map_err(|e| anyhow!("set __ct_exit: {e}"))?;
        }
        // Stash the initial size as numbers on globalThis. The runtime
        // dispatches __ct_dispatch_resize on resize, which the JS-side
        // helper picks up and updates these.
        // (The useStdout/useStdin hooks read __ct_initial_cols / __ct_initial_rows
        //  and listen for __ct_dispatch_resize — no separate JS function needed.)
        global
            .set("__ct_initial_cols", cols as i64)
            .map_err(|e| anyhow!("set initial_cols: {e}"))?;
        global
            .set("__ct_initial_rows", rows as i64)
            .map_err(|e| anyhow!("set initial_rows: {e}"))?;

        // Bare-minimum globals the bundle can depend on without crossing
        // into a Vite shim. requestAnimationFrame is a no-op-ish
        // re-paint scheduler so libraries that auto-arm paint don't trip.
        ctx.eval::<(), _>(
            br#"
            (function(){
              if (globalThis.__ct_raf_queue) return;
              const queue = new Map();
              let nextHandle = 1;
              globalThis.requestAnimationFrame = function(cb) {
                if (typeof cb !== 'function') return 0;
                const h = nextHandle++;
                queue.set(h, cb);
                if (typeof __ct_request_paint === 'function') __ct_request_paint();
                return h;
              };
              globalThis.cancelAnimationFrame = function(h) { queue.delete(h); };
              globalThis.__ct_raf_queue = queue;
              globalThis.__ct_drain_raf = function(now) {
                if (queue.size === 0) return false;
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

        // setTimeout / setInterval — minimal no-DOM polyfills routed through
        // a JS-side queue, fired from the main loop's idle tick.
        // (Phase 1: not wired into the main loop; the queue will accumulate
        //  callbacks and they'll never fire. We expose the API so apps that
        //  call setTimeout don't crash on the missing global — they just
        //  won't see the callback. Real timer support is a TODO.)
        ctx.eval::<(), _>(
            br#"
            (function(){
              if (globalThis.setTimeout) return;
              globalThis.setTimeout = function(){ return 0; };
              globalThis.clearTimeout = function(){};
              globalThis.setInterval = function(){ return 0; };
              globalThis.clearInterval = function(){};
              globalThis.queueMicrotask = function(cb){ try { cb(); } catch(e){} };
            })();
            "#.as_slice(),
        )
        .ok();

        Ok(())
    })?;
    Ok(())
}
