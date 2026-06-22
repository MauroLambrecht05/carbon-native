// "Run this app at boot" wiring. auto-launch handles the per-platform
// shenanigans:
//   - Windows: HKCU\Software\Microsoft\Windows\CurrentVersion\Run registry entry
//   - macOS:   ~/Library/LaunchAgents/<bundle>.plist
//   - Linux:   ~/.config/autostart/<app>.desktop
//
// The app identity comes from the current executable's path + a stable
// name derived from the executable's file stem. Apps that want a
// custom name pass it via __cm_autostart_set_name BEFORE enabling.

use anyhow::Result;
use auto_launch::AutoLaunch;
use rquickjs::{Context as JsContext, Function};
use std::sync::{Mutex, OnceLock};

fn cfg() -> &'static Mutex<(String, Vec<String>)> {
    // (app_name, extra_args). app_name defaults to the executable's
    // file stem so generic apps don't need any setup.
    static C: OnceLock<Mutex<(String, Vec<String>)>> = OnceLock::new();
    C.get_or_init(|| {
        let name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "carbon-mini-app".to_string());
        Mutex::new((name, Vec::new()))
    })
}

fn build() -> Option<AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    let exe_path = exe.to_str()?.to_string();
    let guard = cfg().lock().unwrap();
    let args: Vec<&str> = guard.1.iter().map(|s| s.as_str()).collect();
    Some(AutoLaunch::new(&guard.0, &exe_path, &args))
}

fn map<E: std::fmt::Display>(e: E) -> rquickjs::Error {
    rquickjs::Error::new_from_js_message("Error", "Error", e.to_string())
}

pub fn register(js_ctx: &JsContext) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let g = ctx.globals();

        g.set("__cm_autostart_set_name", Function::new(ctx.clone(), |name: String| -> () {
            let mut guard = cfg().lock().unwrap();
            guard.0 = name;
        })?)?;

        // args_json: a JSON-encoded array of strings; the args the OS
        // should pass to the binary on autostart. Useful for "open
        // minimized" or per-instance hints.
        g.set("__cm_autostart_set_args", Function::new(ctx.clone(), |args_json: String| -> () {
            let mut guard = cfg().lock().unwrap();
            guard.1 = serde_json::from_str(&args_json).unwrap_or_default();
        })?)?;

        g.set("__cm_autostart_enable", Function::new(ctx.clone(), || -> rquickjs::Result<()> {
            let a = build().ok_or_else(|| rquickjs::Error::new_from_js_message(
                "Error", "Error", "no current_exe".to_string(),
            ))?;
            a.enable().map_err(map)
        })?)?;

        g.set("__cm_autostart_disable", Function::new(ctx.clone(), || -> rquickjs::Result<()> {
            let a = build().ok_or_else(|| rquickjs::Error::new_from_js_message(
                "Error", "Error", "no current_exe".to_string(),
            ))?;
            a.disable().map_err(map)
        })?)?;

        g.set("__cm_autostart_is_enabled", Function::new(ctx.clone(), || -> bool {
            build().and_then(|a| a.is_enabled().ok()).unwrap_or(false)
        })?)?;

        Ok(())
    })?;
    Ok(())
}
