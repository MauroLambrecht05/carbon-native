// carbon-core — shared invariants across every carbon backend.
//
// What lives here is exactly what every carbon runtime that uses rquickjs +
// carbon.toml + the standard IPC envelope needs:
//   - `config`  carbon.toml manifest schema + parser
//   - `ipc`     wire envelope: { id, fn, args } / { id, ok | error }
//   - `shell`   rquickjs Shell + capability-bound host imports
//
// What does NOT live here:
//   - The window + renderer integration (wry, versoview, tao+skia) — backend-specific.
//   - The file watcher transport — webview2 uses tao::EventLoopProxy, verso
//     uses crossbeam_channel; that divergence is by design.
//   - The IPC handler itself — each backend wires the wire envelope into
//     its own webview's postMessage / fetch / etc.
//
// Backends opt into core piecemeal. carbon-mini doesn't currently use any of
// these because it has no IPC envelope (JS calls Rust functions in-process)
// and no carbon.toml today; it'll wire in when those features land.

pub mod config;
pub mod ipc;
pub mod shell;
