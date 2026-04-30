# Plugin Loader (carbon-mini)

Carbon's plugin loader lives at `runtimes/mini/src/plugin_loader.rs` and
its host-side ABI surface at `runtimes/mini/src/host_exports.rs`. Together
they implement the runtime side of the C ABI defined in
`packages/carbon-sdk/include/carbon_plugin.h` (v1.0).

This document describes the loader's architecture, lifecycle, capability
model, and troubleshooting steps.

## Architecture

```
+------------------------+        +-----------------------------+
|  carbon.toml           |        |  packages/carbon-sdk        |
|  [plugins]             |        |  Manifest / CarbonApp / FFI |
|  audio = { ... }       |        +-----------------------------+
+-----------+------------+                       |
            |                                    |
            v                                    v
+------------------------+        +-----------------------------+
|  plugin_loader.rs      |<------>|  carbon_audio.dll           |
|   - resolve path       |  dlopen|   carbon_plugin_manifest    |
|   - parse manifest     |  dlsym |   carbon_plugin_register    |
|   - check capabilities |        |   carbon_plugin_*_reload    |
|   - dispatch lifecycle |        |   carbon_plugin_*_paint     |
+-----------+------------+        +--------------+--------------+
            |                                     |
            | exports (linker /EXPORT)            |
            v                                     v
+------------------------+        +-----------------------------+
|  host_exports.rs       |<-------|  GetProcAddress(            |
|   carbon_js_get_context|        |    GetModuleHandle(NULL),   |
|   carbon_js_set_*      |        |    "carbon_js_get_context") |
|   host_push_event      |        +-----------------------------+
|   host_request_paint   |
|   host_alloc / free    |
+------------------------+
```

The loader runs on the JS thread (the tao event loop's main thread). The
`carbon_js_*` host helpers also run on the JS thread; calling them from a
plugin worker thread returns `CARBON_ERR_NO_CTX` (-4). For cross-thread
communication, plugins push events via `app->push_event(...)` which routes
through the tao `EventLoopProxy` and lands as
`UserEvent::PluginEvent { name, payload }` on the main loop, then is
dispatched into JS as `globalThis.__carbon_on_event(name, payloadJson)`.

## Load order

Inside `runtimes/mini/src/main.rs`:

1. Build window + softbuffer surface.
2. Build rquickjs `Runtime` + `Context`.
3. Register host imports (`__cm_create_node`, `console.log`, etc.).
4. **Plugin bootstrap**:
   * Mark the current thread as the JS thread.
   * Install `EventLoopProxy` into `host_exports`.
   * Build a pinned `HostCarbonApp` (heap-allocated `Box`).
   * Set the JS context pointer from `ctx.as_raw().as_ptr()`.
   * Install the `__carbon_on_event` JS dispatcher.
   * `PluginRegistry::load_from_config(...)` resolves paths, parses
     manifests, validates ABI versions, and verifies capability grants.
5. Eval the JS bundle.
6. `dispatch_register()` — every loaded plugin's
   `carbon_plugin_register(app)` runs. Plugins typically install JS globals
   here.
7. Enter the event loop.

## Lifecycle hooks

| Hook              | When fired                                 |
|-------------------|--------------------------------------------|
| `register`        | Once, after the bundle has been evaluated. |
| `before_reload`   | At HMR, before `__cm_hmr_reset`.           |
| `after_reload`    | At HMR, after the bundle has been re-eval'd. |
| `before_paint`    | Each frame, before tiny-skia paints.       |
| `after_paint`     | Each frame, after `buffer.present()`.      |
| `on_resize`       | Each `WindowEvent::Resized`. `app.window_width/height` are updated first. |
| `on_shutdown`     | At `WindowEvent::CloseRequested`, before plugin DLLs are unloaded. |

> **Note on `before_paint`.** The current carbon-mini paint pipeline
> allocates its tiny-skia `Pixmap` inside `paint::paint`. Until the GPU
> canvas is migrated into a plugin (Agent 4), `dispatch_before_paint` is
> called with an empty `&mut [u8]` slice — plugins that only need a
> notification (e.g., FPS counters) work today; plugins that need to read
> or write pixels will work after Agent 4 lifts the Pixmap allocation.

## carbon.toml `[plugins]` schema

Three accepted forms:

```toml
[plugins]
# 1. Bool — auto-resolve <project_dir>/plugins/<name>.<dll|so|dylib>
audio = true

# 2. String — explicit path (absolute or relative to project_dir)
image = "plugins/carbon-image.dll"

# 3. Full table — explicit path + capability grants
[plugins.canvas]
path = "../../target/release/carbon_canvas.dll"
capabilities = ["gpu", "fs.read"]
```

Auto-resolution (form 1) tries `<name>.<ext>`, `<name_with_underscores>.<ext>`,
`<name-with-hyphens>.<ext>`, and the same with a `lib` prefix on POSIX.

If the section is missing, the loader is a no-op — no behavior change for
existing apps.

## Capability model

A plugin's manifest declares `capabilities.required` and
`capabilities.optional`. The loader refuses to load any plugin whose
required capabilities are not all present in the host's
`[plugins.<name>] capabilities = [...]`. Optional capabilities are not
checked — plugins gate features on them at runtime via their own logic.

**Example failure** when the host hasn't granted what the plugin needs:

```
[carbon-mini-plugin] FAILED to load `audio`: plugin requires
capabilities ["audio.output"] but [plugins.audio] only grants []. Add
them to carbon.toml:
  [plugins.audio]
  capabilities = ["audio.output"]
  hint: check carbon.toml [plugins.audio] capabilities and the dll path.
```

## Host symbol exports

The Rust SDK resolves host helpers via
`GetProcAddress(GetModuleHandle(NULL), "carbon_js_…")` on Windows and
`dlsym(RTLD_DEFAULT, "carbon_js_…")` on POSIX. For these to find the
symbols, carbon-mini's binary must publish them in its export table:

* **Windows** (MSVC linker): `runtimes/mini/build.rs` emits
  `cargo:rustc-link-arg-bins=/EXPORT:<sym>` for each symbol.
* **Linux/macOS**: same `build.rs` emits `-rdynamic`.

Verify exports work after a release build:

```
# Windows (Developer Command Prompt or VS Powershell)
dumpbin /EXPORTS target/release/carbon-mini.exe | findstr carbon_js

# Linux
nm -D target/release/carbon-mini | grep carbon_js

# macOS
nm -gU target/release/carbon-mini | grep carbon_js
```

Expected output (Windows):

```
1    0 0004E4DE carbon_js_eval = carbon_js_eval
2    1 0004E61A carbon_js_get_context = carbon_js_get_context
3    2 0004E642 carbon_js_set_global_function = carbon_js_set_global_function
4    3 0004E8A8 carbon_js_set_global_number = carbon_js_set_global_number
5    4 0004E989 carbon_js_set_global_string = carbon_js_set_global_string
```

## Troubleshooting

### "missing `carbon_plugin_register`"
The plugin DLL was built but the `carbon_plugin!` macro wasn't expanded
(e.g., the source includes the macro behind `#[cfg(some_feature)]` and the
feature wasn't enabled). Ensure the plugin's lib.rs has an unconditional
`carbon_plugin! { register: …, manifest: … }` block.

### "ABI major mismatch"
The plugin was built against a different `CARBON_PLUGIN_ABI_VERSION_MAJOR`
than the runtime. Check `packages/carbon-sdk/include/carbon_plugin.h` —
the major version is compiled into both sides. Recompile the plugin
against the matching SDK version.

### "manifest is not valid UTF-8"
Almost always means a static initializer in the plugin DLL ran amok and
overwrote the manifest's static `CString`. Run the plugin's tests under
ASan / Miri to catch the corruption.

### "could not auto-resolve plugin"
The loader looked in `<project_dir>/plugins/<name>.dll` (or platform
equivalent) and didn't find it. Either copy the built artifact there, or
specify an explicit `path = "..."` in carbon.toml.

### `carbon_js_*` returns `CARBON_ERR_NO_CTX` (-4) from a plugin
The plugin called a `carbon_js_*` helper from a worker thread. JS context
access is single-threaded; route through `app->push_event(...)` instead.

### Plugin globals disappear after HMR
The bundle re-eval clobbers any global the plugin installed via
`carbon_js_set_global_*`. Implement `carbon_plugin_after_reload` and
re-install your globals from there. The runtime calls it after every
`__cm_hmr_reset` + bundle re-eval.

## Forward references

* GPU canvas, audio, and image are still baked into carbon-mini today.
  Agent 4 will migrate them to plugin DLLs that consume this loader. The
  `[plugins]` section in carbon.toml is forward-compatible — it can
  already grant capabilities to plugins that don't yet exist.
* `before_paint`'s slice argument is currently empty (see "Lifecycle
  hooks" note above). Once the canvas plugin lands, `paint::paint` will
  hand the real `Pixmap` data to `dispatch_before_paint`.
