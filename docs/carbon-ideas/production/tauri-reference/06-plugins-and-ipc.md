# Plugins and IPC

> Sourced from training knowledge of Tauri 2.x; verify against current docs before implementation.

Canonical references:
- https://v2.tauri.app/plugin/
- https://v2.tauri.app/develop/plugins/
- https://v2.tauri.app/develop/calling-rust/
- https://v2.tauri.app/develop/calling-frontend/

## Plugin Anatomy

A v2 plugin is **three coordinated artifacts**:

```
tauri-plugin-foo/
├── Cargo.toml                # Rust crate (lib)
├── build.rs                  # tauri_plugin::Builder::new(COMMANDS).build()
├── src/
│   ├── lib.rs                # init() builder, command registration
│   ├── commands.rs           # #[tauri::command] handlers
│   ├── desktop.rs            # desktop impl
│   ├── mobile.rs             # mobile impl shim (calls Kotlin/Swift)
│   └── models.rs
├── permissions/              # *.toml — see 05-capabilities-v2.md
│   ├── default.toml
│   └── *.toml
├── android/                  # Android library project (Gradle + Kotlin)
│   └── src/main/java/.../FooPlugin.kt
├── ios/                      # Swift Package
│   └── Sources/FooPlugin/FooPlugin.swift
├── guest-js/                 # TypeScript wrapper
│   └── index.ts              # exports invoke() wrappers as ergonomic functions
├── package.json              # @tauri-apps/plugin-foo (npm)
├── rollup.config.js          # bundles guest-js → dist-js/
└── dist-js/                  # built JS (esm/cjs)
```

### Rust Side (`src/lib.rs`)

```rust
use tauri::{plugin::{Builder, TauriPlugin}, Manager, Runtime};

mod commands;

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::<R>::new("foo")
        .invoke_handler(tauri::generate_handler![commands::ping, commands::echo])
        .setup(|app, api| {
            #[cfg(mobile)]
            let handle = api.register_android_plugin("pro.delaware.foo", "FooPlugin")?;
            #[cfg(desktop)]
            let _ = api;
            app.manage(/* state */);
            Ok(())
        })
        .on_event(|app, event| { /* run/exit hooks */ })
        .build()
}
```

### App Registration

```rust
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_foo::init())
        .invoke_handler(tauri::generate_handler![/* app commands */])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

## `tauri plugin add` / `tauri add`

`tauri add foo` does:
1. `cargo add tauri-plugin-foo`
2. `npm install @tauri-apps/plugin-foo`
3. Edits `src-tauri/src/lib.rs` to insert `.plugin(tauri_plugin_foo::init())`
4. Adds `"foo:default"` to `capabilities/default.json`

`tauri plugin new` scaffolds a standalone plugin repo; `tauri plugin init` scaffolds inside the current app (good for in-tree plugins shared by a workspace).

## `invoke` — Frontend → Rust

```ts
import { invoke } from '@tauri-apps/api/core';

const result: string = await invoke('greet', { name: 'World' });
```

Rust handler:

```rust
#[tauri::command]
async fn greet(name: String, app: tauri::AppHandle) -> Result<String, String> {
    Ok(format!("Hello {name} from {}", app.config().identifier))
}
```

Pipeline:
1. JS calls `invoke('greet', { name })`.
2. `@tauri-apps/api/core` posts to `window.__TAURI_INTERNALS__.postMessage` (or `window.ipc.postMessage` on legacy webviews).
3. Webview sends a structured IPC message containing window label, command name, args (serialized via `serde_json` or raw bytes when using `Channel`/`InvokeBody::Raw`).
4. Rust core resolves the originating window, runs the **ACL check** (see 05-capabilities-v2.md).
5. Args are deserialized with `serde`. `tauri::AppHandle`, `tauri::Window`, `tauri::State<T>` are auto-injected by the macro.
6. Handler returns `Result<T, E>`; success serialised to JSON; error rejects the JS Promise.
7. Response routed back via the same IPC channel keyed by callback id.

## Channels — Streaming

For high-throughput data (logs, progress, binary streams):

```ts
import { Channel, invoke } from '@tauri-apps/api/core';

const onProgress = new Channel<{ percent: number }>();
onProgress.onmessage = (m) => console.log(m.percent);
await invoke('start_job', { onProgress });
```

```rust
use tauri::ipc::Channel;

#[tauri::command]
async fn start_job(on_progress: Channel<serde_json::Value>) -> Result<(), String> {
    for i in 0..=100 {
        on_progress.send(serde_json::json!({ "percent": i })).map_err(|e| e.to_string())?;
    }
    Ok(())
}
```

Channels are unidirectional Rust → JS. Use `InvokeBody::Raw(Vec<u8>)` for binary payloads to skip JSON.

## Events — Pub/Sub

```ts
import { listen, emit } from '@tauri-apps/api/event';
const unlisten = await listen<string>('user-login', (e) => console.log(e.payload));
await emit('user-action', 'click');
```

```rust
use tauri::Emitter;
app.emit("user-login", "alice").unwrap();
app.emit_to("settings", "theme-changed", "dark").unwrap();   // target a specific window
```

Differences vs `invoke`:
- Events are fire-and-forget; no return value.
- Multiple listeners per event.
- Routed by window label (`emit_to`) or broadcast (`emit`).
- ACL governs `core:event:allow-emit`, `core:event:allow-listen`.

## Custom Protocols

Apps serve frontend assets via the built-in `tauri://` protocol. Custom protocols can be registered:

```rust
tauri::Builder::default()
    .register_uri_scheme_protocol("myproto", |_app, request| {
        let path = request.uri().path();
        tauri::http::Response::builder()
            .status(200)
            .header("content-type", "text/plain")
            .body(format!("got {path}").into_bytes())
            .unwrap()
    });
```

Frontend fetches `myproto://anything/path`. The default `asset://` scheme (controlled by `app.security.assetProtocol`) is the safe way to serve local files into the webview.

## Mobile Plugins

For Android/iOS, the plugin's `setup` calls `api.register_android_plugin(...)` / `api.register_ios_plugin(...)`. The native side defines a class with `@Command`-annotated methods (Kotlin `@TauriPlugin` / Swift `@objc`). The Rust desktop and mobile branches share command names but compile differently per `cfg(desktop)` / `cfg(mobile)`.

Kotlin example:

```kotlin
@TauriPlugin
class FooPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun ping(invoke: Invoke) {
        val msg = invoke.parseArgs(PingArgs::class.java).message
        val ret = JSObject().put("value", msg)
        invoke.resolve(ret)
    }
}
```

Swift example:

```swift
class FooPlugin: Plugin {
    @objc public func ping(_ invoke: Invoke) throws {
        let args = try invoke.parseArgs(PingArgs.self)
        invoke.resolve(["value": args.message])
    }
}
```

## Official First-Party Plugins (selection)

`shell`, `fs`, `dialog`, `http`, `notification`, `os`, `process`, `updater`, `store`, `sql`, `log`, `clipboard-manager`, `global-shortcut`, `window-state`, `single-instance`, `websocket`, `deep-link`, `autostart`, `positioner`, `stronghold`, `biometric` (mobile), `barcode-scanner` (mobile), `nfc` (mobile), `haptics` (mobile), `cli`, `upload`.

Each ships with a default permission set (`<plugin>:default`) — usually a conservative subset.
