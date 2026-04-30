# 01 — Plugin ABI

This document defines what a Carbon plugin *is* at the operating-system
level: one shared library exporting one symbol, conforming to a
v-table contract that the host calls and the plugin returns.

It is the load-bearing document for anyone writing an alternative
language binding (Go, C++, Nim, …). The Rust and Zig SDKs are reference
implementations of what's described here.

## 1. What a plugin compiles to

| Platform | Artifact extension | Crate type / build kind |
|----------|--------------------|-------------------------|
| Windows  | `.dll`             | `cdylib`                |
| Linux    | `.so`              | `cdylib`                |
| macOS    | `.dylib`           | `cdylib`                |

The host loads it with `LoadLibraryW` / `dlopen`. There is no
intermediate format (no WASM, no pre-link IR).

## 2. The single exported symbol

Every Carbon plugin exports exactly one symbol:

```c
int32_t carbon_plugin_entry(const CarbonHostV1 *host, CarbonPluginV1 *plugin_out);
```

Returning `0` means *loaded*; any non-zero value is a structured failure
code (see `CarbonInitError` in §6). The symbol name is fixed; the host
does not search.

The plugin's `entry` does three things:

1. **Negotiate the ABI.** Inspect `host->abi_version`. If it is older
   than the plugin's minimum, write
   `CarbonInitError::HostTooOld` to `plugin_out->init_error` and return
   non-zero.
2. **Negotiate permissions.** Iterate `host->permissions` (a slice).
   Refuse to load (with `CarbonInitError::PermissionDenied`) if a
   *required* capability was not granted; degrade gracefully if an
   *optional* one was withheld.
3. **Populate `plugin_out`.** Fill in command/event tables, the
   `lifecycle` v-table (init, suspend, resume, unload), and a `userdata`
   pointer the host will hand back on every call.

The Rust SDK's `#[entry]` macro and the Zig template's `carbon_plugin_entry`
both expand to this contract.

## 3. The host v-table

```c
typedef struct CarbonHostV1 {
    uint32_t abi_version;          // 1
    uint32_t struct_size;          // sizeof(CarbonHostV1) — for forward compat

    /* Identity */
    const char *plugin_name;       // null-terminated, lifetime = whole plugin life
    const char *host_version;      // semver of the engine, e.g. "0.4.2"

    /* Capabilities the user granted (read-only slice). */
    const CarbonCapability *permissions;
    uintptr_t                permissions_len;

    /* Config from plugin.toml [config], pre-validated. */
    CarbonValue config;            // MessagePack-shaped tagged union

    /* Async runtime — opaque tokio handle on Rust hosts. */
    void *runtime;
    int32_t (*runtime_spawn)(void *runtime, CarbonTask task);

    /* IPC. */
    int32_t (*emit)(void *host, CarbonEvent ev);
    int32_t (*invoke)(void *host, CarbonInvoke inv); // inter-plugin RPC

    /* Resource handles. */
    CarbonHandleId (*handle_register)(void *host, CarbonHandleVTable *vt, void *obj);
    int32_t        (*handle_release)(void *host, CarbonHandleId id);

    /* Logging / tracing. */
    void (*log)(void *host, CarbonLogRecord rec);

    /* Devtools metrics. */
    void (*metric_counter)(void *host, const char *name, int64_t delta);
    void (*metric_gauge)(void *host, const char *name, double value);
    void (*metric_histogram)(void *host, const char *name, double sample);

    /* The host pointer threaded into every callback. */
    void *host_ctx;
} CarbonHostV1;
```

`struct_size` is the **single most important field** for forward
compatibility. The host fills it with `sizeof(CarbonHostV1)` at compile
time; older plugins compiled against a smaller struct simply never read
the trailing fields. New fields are *only* appended; existing fields
never move.

## 4. The plugin v-table

```c
typedef struct CarbonPluginV1 {
    uint32_t abi_version;          // 1, written by the plugin
    uint32_t struct_size;          // sizeof(CarbonPluginV1)

    void *userdata;                // plugin-owned, passed back to every callback

    /* Lifecycle. */
    int32_t (*on_ready)   (void *ud);
    int32_t (*on_suspend) (void *ud);
    int32_t (*on_resume)  (void *ud);
    void    (*on_unload)  (void *ud);

    /* Optional persistence across hot reloads. */
    int32_t (*persist_save) (void *ud, CarbonByteBuf *out);
    int32_t (*persist_load) (void *ud, CarbonBytes data);

    /* Command table. */
    const CarbonCommandEntry *commands;
    uintptr_t                 commands_len;

    /* Declared event names — used by the host to validate emits. */
    const CarbonEventDecl *events;
    uintptr_t              events_len;

    /* Set by entry() when it returns non-zero. Read by the host for diagnostics. */
    CarbonInitError init_error;
} CarbonPluginV1;
```

Every command entry is:

```c
typedef struct CarbonCommandEntry {
    const char *name;              // matches plugin.toml [commands]
    CarbonCommandKind kind;        // SYNC, ASYNC, STREAMING
    int32_t (*invoke)(void *ud, CarbonCall *call);
} CarbonCommandEntry;
```

`CarbonCall` is opaque to plugins; SDK bindings provide accessors
(`call.args::<T>()`, `call.cancel_token()`, `call.reply(value)`).
A `kind = ASYNC` handler returns `0` synchronously and *must* eventually
call `call.reply(...)` from the runtime. The host enforces a
configurable per-command timeout (default 30s).

## 5. Calling convention & panic safety

- All function pointers use the platform C calling convention
  (`extern "C"` in Rust, `callconv(.C)` in Zig).
- Plugins **must not** unwind across the FFI boundary. Rust plugins are
  built with `panic = "abort"`; the SDK additionally wraps every
  callback in `std::panic::catch_unwind` and translates a caught panic
  to a structured `Reply::error(...)`. Zig plugins use `errdefer` on
  every entry path.
- Pointers crossing the boundary are valid for the duration of the call
  unless the API explicitly says otherwise (e.g. `plugin_name` is valid
  for the whole plugin life).
- The host must not retain pointers into plugin memory across `on_unload`.

## 6. Init failure codes

```c
typedef enum CarbonInitError : uint32_t {
    CarbonInitError_None              = 0,
    CarbonInitError_HostTooOld        = 1,  // plugin needs newer ABI
    CarbonInitError_HostTooNew        = 2,  // plugin couldn't recognise it
    CarbonInitError_PermissionDenied  = 3,  // required capability missing
    CarbonInitError_ConfigInvalid     = 4,  // [config] failed plugin's check
    CarbonInitError_OutOfMemory       = 5,
    CarbonInitError_Internal          = 6,  // generic — see log
} CarbonInitError;
```

The host surfaces these in devtools and in the CLI's `carbon dev`
output. A `PermissionDenied` failure is *expected* during development —
the user adds the permission to `carbon.config.ts` and reload succeeds.

## 7. Forward compatibility playbook

Adding a new host capability:

1. Append a new field to `CarbonHostV1`. **Never** insert in the middle.
2. Bump no version — `struct_size` carries the information.
3. SDKs that target the new field compile-time-check the field's offset
   against `host->struct_size` before reading.

Removing or changing semantics: bump `abi_version` to 2. The host
shipping that change will run a `CarbonHostV2` v-table; old plugins
compiled against v1 either still work (if v1 is still emitted) or are
refused at load.

## 8. Alternatives considered

- **`dlsym` per capability** — lookup-on-demand. Rejected: every new
  feature would force every plugin to recompile to *see* it.
- **COM-style nested v-tables (IUnknown / QueryInterface)** — overkill;
  Carbon does not need runtime feature negotiation per call.
- **Symbol versioning (`@@CARBON_1`)** — Linux-only, breaks Windows.
  We do versioning in our own struct field instead.
- **A C++ class with virtual methods** — same idea but ABI-fragile
  across compilers. The flat C v-table is the lowest common denominator
  every language binds cleanly.
