# {{plugin_name}}

A Carbon native plugin (Zig). Compiles to a shared library
(`.dll` / `.so` / `.dylib`) that the Carbon host loads at runtime.

Commands you register become callable from TS via:

```ts
const reply = await invoke("{{plugin_name}}::echo", { message: "hi" });
```

Events you emit are subscribable:

```ts
const off = listen("{{plugin_name}}::ready", (e) => { ... });
```

## Layout

```
{{plugin_name}}/
├─ build.zig            shared lib + test + check + bench steps
├─ build.zig.zon        carbon_plugin dep pinned by the CLI
├─ plugin.toml          manifest — see ../../docs/10-manifest-schema.md
├─ CHANGELOG.md
├─ src/
│  ├─ root.zig          module root; re-exports public API
│  ├─ main.zig          exported carbon_plugin_entry (FFI boundary)
│  ├─ state.zig         plugin-wide state + Snapshot for hot reload
│  ├─ config.zig        typed view of [config.schema]
│  ├─ errors.zig        error set + Reply mapping; stable kind() strings
│  ├─ events.zig        typed wrappers around Context.emit
│  ├─ permissions.zig   capability negotiation
│  ├─ commands/         one file per registered command
│  ├─ handles/          long-lived resources surfaced via Handle(T)
│  └─ abi/              opt-out FFI glue (empty by default)
└─ tests/
   ├─ integration.zig   mock-host harness; full path, no dlopen
   └─ bench.zig         dispatch / codec micros (`zig build bench`)
```

## Building

The Carbon CLI (`carbon dev`, `carbon build`) builds plugins
automatically and copies the artifact next to the app bundle. To build
manually:

```sh
zig build                              # debug shared lib
zig build -Doptimize=ReleaseSmall      # release (RSS-optimised)
zig build -Doptimize=ReleaseFast       # release (throughput-optimised)
zig build test                         # mock-host integration tests
zig build check                        # fast type-check, no codegen
zig build bench                        # microbenchmarks
```

Build options:

| Flag                       | Default | Effect                                    |
|----------------------------|---------|-------------------------------------------|
| `-Ddevtools=true`          | false   | Emit custom devtools metrics              |
| `-Dhot_reload=true`        | true    | Compile in `Persist` snapshot hooks       |

## Workflow

When you grow the plugin:

1. **Need a capability?** Add it to `plugin.toml::permissions.required`
   (or `optional`). Mirror in `src/permissions.zig::required`.
2. **Add config?** Add a row in `[config.schema]`, mirror the field in
   `Config`. `carbon plugin check` flags drift.
3. **Add a command?** Drop a file in `src/commands/`, register it in
   `commands/mod.zig::register`, declare in `[commands]`. Add a test in
   `tests/integration.zig`.
4. **Add an event?** Add a row in `[events]`, declare a typed wrapper
   in `src/events.zig`.
5. **Add a long-lived resource?** Define the type in
   `src/handles/<name>.zig` with a `deinit(self: *T) void`. Return
   `carbon.Handle(T).init(...)` from a command.

## Hot reload

`hot_reload = true` in `plugin.toml` makes the host re-`dlopen` the
.dll on mtime change. The default `Snapshot` preserves the call
counter; everything else is rebuilt fresh. Extend `Snapshot` and the
restore path in `state.zig` for more continuity. Cross-version
mismatches return `error.SnapshotSchemaMismatch` and the host falls
back to fresh init — by design, not a crash.

## Where to read next

- [`../../ARCHITECTURE.md`](../../ARCHITECTURE.md) — top-level design.
- [`../../docs/01-plugin-abi.md`](../../docs/01-plugin-abi.md) — what
  `carbon_plugin_entry` actually has to do.
- [`../../docs/02-permission-model.md`](../../docs/02-permission-model.md) — capability negotiation.
- [`../../docs/04-lifecycle-and-hot-reload.md`](../../docs/04-lifecycle-and-hot-reload.md) — `Snapshot`, suspend/resume, quarantine.

## License

MIT.
