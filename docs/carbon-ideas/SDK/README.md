# Carbon SDK

The Carbon SDK is the contract between the Carbon host engine and the
native plugins it loads. If you are extending a Carbon app with code
that needs to call OS APIs, talk to a database, do CPU-heavy work
off-frame, or wrap a native library, this is where you start.

## What's in the box

| Path                     | Purpose                                                     |
|--------------------------|-------------------------------------------------------------|
| `ARCHITECTURE.md`        | Top-level architecture; read this first.                    |
| `docs/`                  | Per-subsystem deep-dives (ABI, IPC, permissions, …).        |
| `template/rust/`         | Mature Rust plugin scaffold — the recommended path.         |
| `template/zig/`          | Zig plugin scaffold — first-class but smaller surface.      |
| `examples/counter-app/`  | Trivial TS-only app; smoke-test the runtime.                |
| `examples/system-info-app/` | TS app + native plugin; exercises handles, events, draw, permissions. |

## Five-minute tour

1. **Read `ARCHITECTURE.md`.** Sections 2 and 3 will tell you whether
   the model fits your problem.
2. **Skim [`docs/01-plugin-abi.md`](docs/01-plugin-abi.md).** It defines
   what a "plugin" actually is at the OS level — one shared library
   exporting one symbol.
3. **Open [`examples/system-info-app/`](examples/system-info-app/).** It
   has both halves: a TS app and a Rust plugin that ships handles for
   long-running watches, declares filesystem permissions, and draws a
   custom CPU graph using a `draw` block.
4. **`carbon plugin create my-plugin --use-rust`** to scaffold your own
   from `template/rust/`. The CLI fills in the `{{placeholders}}`,
   registers the plugin in `carbon.config.ts`, and wires the build.

## What changed in this revision

- The architecture is now fully specified: ABI, IPC, lifecycle,
  permissions, handles, threading, devtools, RPC, versioning — each in
  its own document with alternatives considered.
- The Rust template is now a working API surface: `carbon-plugin`
  defines `Context`, `Call`, `Reply`, `Error`, `Handle<T>`, the
  `#[command]` and `#[entry]` macros (shape only), the `Persist` trait
  for hot-reload state, and a tracing bridge to the host log channel.
- The Zig template mirrors the Rust template idiomatically — error sets
  instead of `Error`, allocator passing instead of global state,
  comptime field-walking instead of `serde::Deserialize`.
- A second example, `system-info-app`, exercises the surface end-to-end.
- A test harness (`carbon-plugin-test`) is described and stubbed: it
  runs your plugin against a mock host so you can `cargo test` /
  `zig build test` without spinning up the real engine.

## Status

This SDK targets ABI version **1**. Wire format version **1**
(MessagePack with the framing described in
[`docs/03-ipc-protocol.md`](docs/03-ipc-protocol.md)).

The shape is stable. The crate that backs it (`carbon-plugin` 0.1) is
pre-1.0 — minor bumps may add APIs, but every example here will continue
to compile against the 0.x line.
