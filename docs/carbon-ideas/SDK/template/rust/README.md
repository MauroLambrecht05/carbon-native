# {{plugin_name}}

A Carbon native plugin (Rust). Compiles to a `cdylib`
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
├─ Cargo.toml         cdylib + rlib, carbon-plugin SDK, lints
├─ plugin.toml        manifest — see ../../docs/10-manifest-schema.md
├─ rustfmt.toml
├─ clippy.toml
├─ .cargo/config.toml build aliases + per-target linker flags
├─ CHANGELOG.md
├─ src/
│  ├─ lib.rs          #[entry] init — perms → config → state → register → emit ready
│  ├─ state.rs        plugin-wide state + Persist for hot reload
│  ├─ config.rs       typed view of [config.schema]
│  ├─ error.rs        Error/Result + Into<Reply>; stable kind() strings
│  ├─ events.rs       typed wrappers around Context::emit
│  ├─ commands/       one file per #[command]
│  ├─ handles/        long-lived resources surfaced as Handle<T>
│  └─ abi/            opt-out FFI glue (empty by default)
└─ tests/
   └─ integration.rs  carbon-plugin-test harness — full path, no dlopen
```

## Building

The Carbon CLI (`carbon dev`, `carbon build`) builds plugins
automatically and copies the artifact next to the app bundle. To build
manually:

```sh
cargo plug                         # alias for `cargo build --release`
cargo test                         # mock-host integration tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Workflow

When you grow the plugin:

1. **Need a capability?** Add it to `plugin.toml::permissions.required`
   (or `optional` if degradation is possible) and grant it in the app's
   `carbon.config.ts`. The host refuses to load otherwise.
2. **Add config?** Add a row in `[config.schema]`, mirror the field in
   `Config`. `carbon plugin check` flags drift.
3. **Add a command?** Drop a file in `src/commands/`, `pub use` it in
   `commands/mod.rs::register`, declare it in `[commands]`. Add a test
   in `tests/integration.rs`.
4. **Add an event?** Add a row in `[events]`, declare a typed wrapper
   in `src/events.rs` via the `event!` macro.
5. **Add a long-lived resource?** Implement `HandleType` for it in
   `src/handles/<name>.rs`; return `Handle<T>` from a command. The TS
   side gets a `using`-friendly Disposable.

## Hot reload

`hot_reload = true` makes the host re-`dlopen` the .dll on mtime
change. The default `Persist` on `State` preserves the call counter
across reload; everything else is dropped. If you need more
continuity, extend `Snapshot` and the `Persist` impl in `state.rs`.

## Where to read next

- [`../../ARCHITECTURE.md`](../../ARCHITECTURE.md) — top-level design.
- [`../../docs/01-plugin-abi.md`](../../docs/01-plugin-abi.md) — what the
  `#[entry]` macro actually expands to.
- [`../../docs/02-permission-model.md`](../../docs/02-permission-model.md) — declaring and enforcing capabilities.
- [`../../docs/04-lifecycle-and-hot-reload.md`](../../docs/04-lifecycle-and-hot-reload.md) — `Persist`, suspend/resume, quarantine.
- [`../../docs/05-resource-handles.md`](../../docs/05-resource-handles.md) — when you need a `Handle<T>`.

## License

MIT.
