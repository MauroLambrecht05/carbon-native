// Native OS integration host imports.
//
// Each submodule wires a small slice of OS functionality into the JS
// context as `__cm_<feature>_*` functions. The companion TypeScript
// package `packages/carbon-native/` exposes a nicer Promise-or-sync API
// over those host imports.
//
// All ops are synchronous (no tokio runtime needed) — for long-running
// operations like child processes we use a handle pattern (spawn returns
// an id, separate read/write/wait/kill calls operate on that id).
//
// Mirrors Tauri's plugin organization (one module per concern) but
// without the dynamic-loading machinery — these are baked into the
// runtime binary because they're tiny (<300 KB total after LTO) and
// every productivity app needs at least some of them.

use anyhow::{anyhow, Result};
use rquickjs::Context as JsContext;
use tao::event_loop::EventLoopProxy;

use crate::UserEvent;

pub mod app;
pub mod autostart;
pub mod clipboard;
pub mod dialog;
pub mod fs;
pub mod keychain;
pub mod net;
pub mod notification;
pub mod invoke;
pub mod log;
pub mod os;
pub mod process;
pub mod pty;
pub mod shell;
pub mod store;
pub mod window;
pub mod window_state;

/// Register every native host import on the JS context. Called once at
/// startup, after `register_host_imports` so `console.log` etc. are
/// already in place for any startup error messages from these modules.
pub fn register_all(js_ctx: &JsContext, proxy: EventLoopProxy<UserEvent>) -> Result<()> {
    fs::register(js_ctx)?;
    process::register(js_ctx)?;
    dialog::register(js_ctx)?;
    shell::register(js_ctx)?;
    clipboard::register(js_ctx)?;
    notification::register(js_ctx)?;
    autostart::register(js_ctx)?;
    window_state::register(js_ctx)?;
    keychain::register(js_ctx)?;
    store::register(js_ctx)?;
    pty::register(js_ctx)?;
    os::register(js_ctx)?;
    log::register(js_ctx)?;
    invoke::register(js_ctx)?;
    // Carbon-native window control. Stash the proxy so the host imports
    // can post window ops back to the event loop.
    window::set_proxy(proxy.clone());
    window::register(js_ctx)?;
    app::register(js_ctx)?;

    // Networking: cache the EventLoopProxy so tokio tasks can post
    // back, register host imports, then eval the JS shim that exposes
    // a Web-compatible `fetch` / `WebSocket` / `Response` / `Headers` /
    // `AbortController` over those host imports.
    net::set_proxy(proxy);
    net::register(js_ctx)?;
    static NET_SHIM: &str = include_str!("net_shim.js");
    js_ctx.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(NET_SHIM.as_bytes())
            .map_err(|e| anyhow!("net_shim eval: {e}"))?;
        Ok(())
    })?;
    Ok(())
}
