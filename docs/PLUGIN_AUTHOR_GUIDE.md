# Plugin author guide (Layer 2)

This is the curated entry point for **writing a native plugin** that the
carbon-mini runtime loads at startup. If you want to consume an existing
plugin from your app's JS, see `BUILD_PLUGINS.md` (the `carbon:*` import
chain) and `PLUGIN_MARKETPLACE.md` (the `carbon add` workflow).

The full ABI reference and language-specific scaffolding live in
[`packages/carbon-sdk/README.md`](../packages/carbon-sdk/README.md). This
doc is the orientation layer on top.

---

## Where Layer 2 fits

```
Layer 1   carbon-mini.exe        the kernel (~1.5 MB)
Layer 2   carbon-audio.dll       ← YOU ARE HERE
Layer 3   solid-three-fiber      pure-JS npm package
Layer 4   carbon-vite-plugin-*   build-time transforms
```

Use Layer 2 when:

- You need Rust / native code (audio I/O, GPU, image decoding, HTTP, SQLite,
  notifications, tray, clipboard, file dialogs, etc.).
- The work needs to happen **at app runtime**, not just at build time.
- The work needs background threads, OS handles, or the `before_paint` /
  `after_paint` hooks.

Use Layer 3 (npm package) when the library is pure JS — no `.node` files, no
`bun:ffi`. See `NATIVE_BINDINGS.md` for the full table of "what works where."

---

## Quickstart (Rust)

```bash
carbon plugin new carbon-clipboard --lang rust
cd carbon-clipboard
carbon plugin build --release
carbon plugin install     # copies the built .dll into the host app's plugins/
```

The scaffolded `src/lib.rs`:

```rust
use carbon_plugin_sdk::{capability::{Capability, Manifest}, carbon_plugin, CarbonApp};

fn register(app: &mut CarbonApp) {
    let _ = app.set_global_string("hello_from_clipboard", "world");
}

fn manifest() -> Manifest {
    Manifest::new("carbon-clipboard", "0.1.0")
        .require_capability(Capability::Custom("clipboard.read".into()))
        .require_capability(Capability::Custom("clipboard.write".into()))
        .module("carbon:clipboard")
        .hook("register")
}

carbon_plugin! {
    register: register,
    manifest: manifest,
}
```

The `carbon_plugin!` macro generates the C ABI exports
(`carbon_plugin_register`, `carbon_plugin_manifest`) and wraps every entry
point in `std::panic::catch_unwind` so a panicking plugin can't unwind across
the language boundary (UB on Windows MSVC).

---

## Lifecycle hooks

Optional hooks the macro can wire up:

```rust
carbon_plugin! {
    register:      register,                 // required
    manifest:      manifest,                 // required
    before_reload: my_before_reload,         // fn(&mut CarbonApp)
    after_reload:  my_after_reload,          // fn(&mut CarbonApp)
    before_paint:  my_before_paint,          // fn(&mut CarbonApp, &mut [u8], u32, u32, u32)
    after_paint:   my_after_paint,           // fn(&mut CarbonApp)
    on_resize:     my_on_resize,             // fn(&mut CarbonApp, u32, u32)
    on_shutdown:   my_on_shutdown,           // fn(&mut CarbonApp)
}
```

When the runtime fires each, what they're for, and the troubleshooting
checklist live in `PLUGIN_LOADER.md`.

**Important: implement `after_reload` if your plugin installs JS globals.**
The bundle re-eval at HMR clobbers anything you put on `globalThis` during
`register`. Re-install your globals from `after_reload` and you're back in
business.

---

## Capabilities

Plugins declare what they need; users grant in `carbon.toml`. The runtime
refuses to load a plugin whose required capabilities aren't granted.

Built-in capability identifiers:

| Capability | Meaning |
|------------|---------|
| `fs.read` / `fs.write` | Filesystem (within the app's globs) |
| `audio.output` / `audio.input` | Speakers / microphone |
| `image.decode` | Image-decode helpers |
| `gpu` | wgpu / D3D / Metal / Vulkan |
| `network` | Outbound sockets / HTTP |
| `system.ui` | Notifications, dialogs, tray |
| `clipboard.read` / `clipboard.write` | OS clipboard |

Custom strings (e.g., `com.example.my-cap`) work via `Capability::Custom`. The
host's grant in `carbon.toml`:

```toml
[plugins.audio]
capabilities = ["audio.output"]
```

---

## Cross-thread events

Background threads (audio analyser, file watcher, network IO) push events
back into JS via `app->push_event(name, json_payload_string)`:

```rust
use carbon_plugin_sdk::push;

std::thread::spawn(move || {
    loop {
        let payload = serde_json::to_string(&fft_buffer()).unwrap();
        let _ = push::push_event_raw(app_ptr, "audio.analyserData", &payload);
    }
});
```

The runtime drains pushed events on the JS thread and invokes
`globalThis.__carbon_on_event(name, payload)`. Calling `carbon_js_*` host
helpers directly from a worker thread returns `CARBON_ERR_NO_CTX` (-4) — JS
context access is single-threaded.

---

## Other languages

- **Zig**: `carbon plugin new my-plugin --lang zig` scaffolds against the C
  header. The Zig SDK is intentionally smaller than the Rust one — manifest
  is a comptime-formatted JSON string. See
  `packages/carbon-sdk/zig/templates/plugin/`.
- **C / C++**: implement `carbon_plugin_register` and `carbon_plugin_manifest`
  against `packages/carbon-sdk/include/carbon_plugin.h`. No SDK needed.

---

## Stable-ABI promise

Once a plugin ABI version ships, it never breaks within a major version.
Adding new functions or hooks bumps `MINOR`; changing existing function
signatures, struct field types, or enum values bumps `MAJOR` and forces every
plugin to recompile. The C-ABI is **the contract** — see
`ARCHITECTURE_RULES.md` for the rule and `packages/carbon-sdk/README.md` for
the SDK contributor's checklist.

---

## See also

- `packages/carbon-sdk/README.md` — full SDK reference (Rust + Zig + C templates)
- `PLUGIN_LOADER.md` — runtime-side loader, lifecycle, troubleshooting
- `PLUGIN_MARKETPLACE.md` — distribution, versioning, `carbon add`
- `ARCHITECTURE_RULES.md` — the four-layer rules
- `NATIVE_BINDINGS.md` — what works in QuickJS vs WebView2
- `BUILD_PLUGINS.md` — Layer 4 (build-time) plugins, the `carbon:*` import chain
