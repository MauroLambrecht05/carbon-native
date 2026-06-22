// HTTP fetch + WebSocket host imports. The JS-facing shim that wraps
// these into a Web-compatible `fetch()` / `WebSocket` is in
// `runtimes/mini/src/native/net_shim.js` (string-included into the
// binary and eval'd at startup).
//
// Architecture:
//   - One tokio runtime lives for the app's lifetime, behind a OnceLock.
//   - Each fetch / ws connection gets a u32 handle id.
//   - The tokio task drives the HTTP/WS protocol asynchronously and
//     posts UserEvent::Fetch*/Ws* back via the EventLoopProxy.
//   - The main-thread event loop receives those events and eval's the
//     JS dispatcher (`__cm_fetch_dispatch_*` / `__cm_ws_dispatch_*`)
//     which then resolves the matching Promise / fires the right
//     event handler.
//   - Cancellation: each fetch task has a tokio AbortHandle; abort()
//     drops the future. WebSockets have a per-id mpsc::Sender that
//     receives close commands.

use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use rquickjs::{Context as JsContext, Function};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tao::event_loop::EventLoopProxy;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio_tungstenite::tungstenite::Message as WsMsg;

use crate::UserEvent;

// ─── Globals ──────────────────────────────────────────────────────────────

pub(crate) fn rt() -> &'static Runtime {
    static R: OnceLock<Runtime> = OnceLock::new();
    R.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("carbon-mini-net")
            .build()
            .expect("tokio runtime build")
    })
}

pub(crate) fn http_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("carbon-mini/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("reqwest client build")
    })
}

fn proxy_slot() -> &'static Mutex<Option<EventLoopProxy<UserEvent>>> {
    static P: OnceLock<Mutex<Option<EventLoopProxy<UserEvent>>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(None))
}

pub(crate) fn post(ev: UserEvent) {
    if let Some(p) = proxy_slot().lock().unwrap().as_ref() {
        let _ = p.send_event(ev);
    }
}

fn next_id() -> u32 {
    static N: OnceLock<Mutex<u32>> = OnceLock::new();
    let m = N.get_or_init(|| Mutex::new(1));
    let mut g = m.lock().unwrap();
    let id = *g;
    *g = g.wrapping_add(1);
    id
}

fn fetch_registry() -> &'static Mutex<HashMap<u32, AbortHandle>> {
    static R: OnceLock<Mutex<HashMap<u32, AbortHandle>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

struct WsHandle {
    tx: mpsc::UnboundedSender<WsCommand>,
    #[allow(dead_code)]
    abort: AbortHandle,
}

enum WsCommand {
    SendText(String),
    SendBinary(Vec<u8>),
    Close { code: u16, reason: String },
}

fn ws_registry() -> &'static Mutex<HashMap<u32, WsHandle>> {
    static R: OnceLock<Mutex<HashMap<u32, WsHandle>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

// ─── Init ─────────────────────────────────────────────────────────────────

pub fn set_proxy(proxy: EventLoopProxy<UserEvent>) {
    *proxy_slot().lock().unwrap() = Some(proxy);
}

// ─── HTTP fetch ───────────────────────────────────────────────────────────

#[derive(serde::Deserialize, Default)]
struct FetchInit {
    #[serde(default)]
    method: Option<String>,
    /// Headers as a flat [[name, value], ...] array — keeps duplicate
    /// names ordered (Set-Cookie etc.). Headers/Map from JS is converted
    /// to this shape by the shim before stringifying.
    #[serde(default)]
    headers: Vec<(String, String)>,
    /// Request body as a UTF-8 string. Binary bodies (Uint8Array,
    /// FormData) are converted to base64 by the shim and prefixed with
    /// `__b64:` so we know to decode.
    #[serde(default)]
    body: Option<String>,
}

fn start_fetch(id: u32, url: String, init_json: String) {
    let init: FetchInit = serde_json::from_str(&init_json).unwrap_or_default();
    let method = init.method.as_deref().unwrap_or("GET").to_string();
    let task = rt().spawn(async move {
        // Build the request
        let method_parsed = match reqwest::Method::from_bytes(method.as_bytes()) {
            Ok(m) => m,
            Err(e) => {
                post(UserEvent::FetchError { id, message: format!("bad method: {e}") });
                return;
            }
        };
        let mut req = http_client().request(method_parsed, &url);
        for (k, v) in &init.headers {
            req = req.header(k, v);
        }
        if let Some(b) = init.body {
            if let Some(b64) = b.strip_prefix("__b64:") {
                use base64::Engine;
                match base64::engine::general_purpose::STANDARD.decode(b64) {
                    Ok(bytes) => req = req.body(bytes),
                    Err(e) => {
                        post(UserEvent::FetchError { id, message: format!("body base64: {e}") });
                        return;
                    }
                }
            } else {
                req = req.body(b);
            }
        }

        // Send + stream the response
        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                post(UserEvent::FetchError { id, message: e.to_string() });
                fetch_registry().lock().unwrap().remove(&id);
                return;
            }
        };
        let status = resp.status().as_u16();
        let mut headers_pairs: Vec<(String, String)> = Vec::new();
        for (k, v) in resp.headers().iter() {
            if let Ok(vs) = v.to_str() {
                headers_pairs.push((k.as_str().to_string(), vs.to_string()));
            }
        }
        let headers_json = serde_json::to_string(&headers_pairs).unwrap_or("[]".to_string());
        post(UserEvent::FetchHeaders { id, status, headers_json });

        // Stream body chunks
        let mut stream = resp.bytes_stream();
        while let Some(item) = stream.next().await {
            match item {
                Ok(chunk) => {
                    post(UserEvent::FetchChunk { id, data: chunk.to_vec() });
                }
                Err(e) => {
                    post(UserEvent::FetchError { id, message: e.to_string() });
                    fetch_registry().lock().unwrap().remove(&id);
                    return;
                }
            }
        }
        post(UserEvent::FetchEnd { id });
        fetch_registry().lock().unwrap().remove(&id);
    });
    fetch_registry().lock().unwrap().insert(id, task.abort_handle());
}

fn abort_fetch(id: u32) {
    if let Some(h) = fetch_registry().lock().unwrap().remove(&id) {
        h.abort();
    }
}

// ─── WebSocket ────────────────────────────────────────────────────────────

fn start_ws(id: u32, url: String) {
    let (tx, mut rx) = mpsc::unbounded_channel::<WsCommand>();
    let task = rt().spawn(async move {
        let stream = match tokio_tungstenite::connect_async(&url).await {
            Ok((s, _resp)) => s,
            Err(e) => {
                post(UserEvent::WsError { id, message: e.to_string() });
                ws_registry().lock().unwrap().remove(&id);
                return;
            }
        };
        post(UserEvent::WsOpen { id });

        let (mut sink, mut source) = stream.split();

        // Two cooperating loops via tokio::select! — one reads incoming
        // frames, the other receives outbound commands from JS.
        let close_code = Mutex::new(1000u16);
        let close_reason = Mutex::new(String::new());
        loop {
            tokio::select! {
                msg = source.next() => {
                    match msg {
                        Some(Ok(WsMsg::Text(s))) => {
                            post(UserEvent::WsMessage { id, data: s.into_bytes(), is_text: true });
                        }
                        Some(Ok(WsMsg::Binary(b))) => {
                            post(UserEvent::WsMessage { id, data: b.to_vec(), is_text: false });
                        }
                        Some(Ok(WsMsg::Close(frame))) => {
                            let (code, reason) = match frame {
                                Some(f) => (u16::from(f.code), f.reason.to_string()),
                                None => (1005, String::new()),
                            };
                            post(UserEvent::WsClose { id, code, reason });
                            break;
                        }
                        Some(Ok(WsMsg::Ping(p))) => {
                            let _ = sink.send(WsMsg::Pong(p)).await;
                        }
                        Some(Ok(_)) => { /* Pong / frame — ignore */ }
                        Some(Err(e)) => {
                            post(UserEvent::WsError { id, message: e.to_string() });
                            break;
                        }
                        None => {
                            let code = *close_code.lock().unwrap();
                            let reason = close_reason.lock().unwrap().clone();
                            post(UserEvent::WsClose { id, code, reason });
                            break;
                        }
                    }
                }
                cmd = rx.recv() => {
                    match cmd {
                        Some(WsCommand::SendText(s)) => {
                            if sink.send(WsMsg::Text(s.into())).await.is_err() { break; }
                        }
                        Some(WsCommand::SendBinary(b)) => {
                            if sink.send(WsMsg::Binary(b)).await.is_err() { break; }
                        }
                        Some(WsCommand::Close { code, reason }) => {
                            *close_code.lock().unwrap() = code;
                            *close_reason.lock().unwrap() = reason.clone();
                            let frame = tokio_tungstenite::tungstenite::protocol::CloseFrame {
                                code: code.into(),
                                reason: reason.into(),
                            };
                            let _ = sink.send(WsMsg::Close(Some(frame))).await;
                            // Loop continues, source will see the Close
                            // and we'll exit cleanly above.
                        }
                        None => break, // sender dropped — client gone
                    }
                }
            }
        }
        ws_registry().lock().unwrap().remove(&id);
    });
    ws_registry().lock().unwrap().insert(id, WsHandle { tx, abort: task.abort_handle() });
}

fn ws_send_text(id: u32, text: String) -> bool {
    if let Some(h) = ws_registry().lock().unwrap().get(&id) {
        h.tx.send(WsCommand::SendText(text)).is_ok()
    } else { false }
}

fn ws_send_binary_b64(id: u32, b64: String) -> bool {
    use base64::Engine;
    let bytes = match base64::engine::general_purpose::STANDARD.decode(&b64) {
        Ok(b) => b,
        Err(_) => return false,
    };
    if let Some(h) = ws_registry().lock().unwrap().get(&id) {
        h.tx.send(WsCommand::SendBinary(bytes)).is_ok()
    } else { false }
}

fn ws_close(id: u32, code: u16, reason: String) {
    if let Some(h) = ws_registry().lock().unwrap().get(&id) {
        let _ = h.tx.send(WsCommand::Close { code, reason });
    }
}

// ─── Register ─────────────────────────────────────────────────────────────

pub fn register(js_ctx: &JsContext) -> Result<()> {
    js_ctx.with(|ctx| -> Result<()> {
        let g = ctx.globals();

        g.set("__cm_fetch_start", Function::new(ctx.clone(), |url: String, init_json: String| -> u32 {
            let id = next_id();
            start_fetch(id, url, init_json);
            id
        })?)?;

        g.set("__cm_fetch_abort", Function::new(ctx.clone(), |id: u32| -> () {
            abort_fetch(id);
        })?)?;

        g.set("__cm_ws_connect", Function::new(ctx.clone(), |url: String| -> u32 {
            let id = next_id();
            start_ws(id, url);
            id
        })?)?;

        g.set("__cm_ws_send_text", Function::new(ctx.clone(), |id: u32, text: String| -> bool {
            ws_send_text(id, text)
        })?)?;

        g.set("__cm_ws_send_binary_b64", Function::new(ctx.clone(), |id: u32, b64: String| -> bool {
            ws_send_binary_b64(id, b64)
        })?)?;

        g.set("__cm_ws_close", Function::new(ctx.clone(), |id: u32, code: u16, reason: String| -> () {
            ws_close(id, code, reason);
        })?)?;

        Ok(())
    })?;
    Ok(())
}
