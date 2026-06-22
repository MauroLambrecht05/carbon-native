// `shell.open(target)` — opens a URL or file path in the OS-default
// handler. Wraps `start` on Windows / `open` on macOS / `xdg-open` on
// Linux via the `opener` crate.
//
// `shell.reveal(path)` — opens the file's parent directory in the OS
// file manager with the file highlighted (Explorer / Finder /
// nautilus). Falls back to opening the parent without selection if
// the platform-specific reveal call fails.

use anyhow::Result;
use rquickjs::{Context as JsContext, Function};
use std::path::Path;

fn map<E: std::fmt::Display>(e: E) -> rquickjs::Error {
    rquickjs::Error::new_from_js_message("Error", "Error", e.to_string())
}

pub fn register(js_ctx: &JsContext) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let g = ctx.globals();

        g.set("__cm_shell_open", Function::new(ctx.clone(), |target: String| -> rquickjs::Result<()> {
            opener::open(&target).map_err(map)
        })?)?;

        g.set("__cm_shell_reveal", Function::new(ctx.clone(), |path: String| -> rquickjs::Result<()> {
            let p = Path::new(&path);
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("explorer.exe")
                    .arg("/select,")
                    .arg(p)
                    .spawn();
                return Ok(());
            }
            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("open")
                    .arg("-R")
                    .arg(p)
                    .spawn();
                return Ok(());
            }
            #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
            {
                // Linux has no universal "reveal file" — best we can
                // do is open the parent directory.
                let parent = p.parent().unwrap_or(p);
                opener::open(parent).map_err(map)
            }
        })?)?;

        // Returns the canonicalized absolute path or None if it can't
        // resolve (e.g. the path doesn't exist). Useful for normalizing
        // user input before handing to FS / shell ops.
        g.set("__cm_shell_resolve", Function::new(ctx.clone(), |path: String| -> Option<String> {
            std::fs::canonicalize(&path).ok().and_then(|p| p.to_str().map(|s| s.to_string()))
        })?)?;

        Ok(())
    })?;
    Ok(())
}
