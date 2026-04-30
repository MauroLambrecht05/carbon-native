# Architecture

How a `nova` Rust plugin is wired into the engine. This is the long-form
companion to the top-level README — read this when you want to understand
*why* the scaffold looks the way it does.

## Three rules to keep in your head

1. **The engine owns the extension points.** Plugins implement `nova::ext::*`
   traits; they don't *declare* extension points, they fill them in.
2. **The folder name is the plugin id.** Cargo package name, `#[nova::plugin]`
   id, and IPC namespace all derive from `env!("CARGO_PKG_NAME")` — typing
   the id twice is impossible.
3. **There is no separate guest-js.** TS bindings are emitted centrally by
   the host build, harvested from this crate's Rust source.

Everything below is a consequence of those three.

## Extension-point inheritance

The engine exports a flat list of traits in `nova::ext`:

```rust
// in the engine
pub mod ext {
    pub trait Commands  { /* method dispatch shape */ }
    pub trait Events    { /* declarative; payloads */ }
    pub trait Widgets   { /* renderer contributions */ }
    pub trait Themes    { /* theme contributions */ }
    pub trait Menus     { /* menu contributions */ }
    pub trait Protocols { /* custom URL schemes */ }
    pub trait Lifecycle { /* engine lifecycle hooks */ }
}
```

A plugin *inherits* an extension point by implementing its trait. This
crate's structure mirrors the trait list one-to-one:

```
nova::ext::Commands   ──►  src/extensions/commands/mod.rs
nova::ext::Events     ──►  src/extensions/events/mod.rs
nova::ext::Widgets    ──►  src/extensions/widgets/mod.rs
nova::ext::Themes     ──►  src/extensions/themes/mod.rs
nova::ext::Menus      ──►  src/extensions/menus/mod.rs
nova::ext::Protocols  ──►  src/extensions/protocols/mod.rs
nova::ext::Lifecycle  ──►  src/extensions/lifecycle/mod.rs
```

A plugin that doesn't fill some point simply omits the corresponding folder.
There is no manifest section to update. A plugin that fills a point twice
fails to compile (`#[nova::extension]` on duplicate impls is rejected).

When the engine adds a new extension point, every existing plugin keeps
working — they just don't fill it yet.

## Discovery

Extension impls are pulled into a global table at link time using an
`inventory`-style mechanism baked into `#[nova::plugin]` and
`#[nova::extension]`. The host binary's `nova::App::run()` iterates this
table at startup; plugins are *not* explicitly listed by the host, the way
they would be in Tauri's `.plugin(...)` chain.

```text
                 ┌──────────────────────────┐
                 │    nova::ext inventory   │   (link-time-populated)
                 ├──────────────────────────┤
                 │  Plugin "my-plugin"      │
                 │   ├── Commands  ────────►│  src/extensions/commands/
                 │   ├── Events    ────────►│  src/extensions/events/
                 │   ├── Widgets   ────────►│  src/extensions/widgets/
                 │   ├── Themes    ────────►│  src/extensions/themes/
                 │   ├── Menus     ────────►│  src/extensions/menus/
                 │   ├── Protocols ────────►│  src/extensions/protocols/
                 │   └── Lifecycle ────────►│  src/extensions/lifecycle/
                 │  Plugin "other-plugin"   │
                 │   └── Commands  ────────►│  ...
                 └──────────────────────────┘
                              │
                              ▼
                 ┌──────────────────────────┐
                 │     nova::App::run()     │  iterates, mounts each impl
                 └──────────────────────────┘
```

Practical consequence: a plugin appears in the host simply by being a
dependency in `Cargo.toml`. No config flip, no `.plugin(my_plugin::init())`
chain to maintain.

## Identity

`#[nova::plugin]` — applied to the `Plugin` struct in `src/plugin.rs` —
expands roughly to:

```rust
impl nova::Plugin for Plugin {
    fn id() -> &'static str { env!("CARGO_PKG_NAME") }
    // …
}

inventory::submit! {
    nova::ext::PluginRegistration {
        id: env!("CARGO_PKG_NAME"),
        constructor: |ctx| Box::pin(Plugin::create(ctx)),
    }
}
```

That's why the folder name *is* the id. Cargo derives the package name from
`[package].name` (which the scaffold sets to match the folder), and the
macro pulls it from there at compile time.

There is no `[plugin].id = "my-plugin"` field anywhere — the only place the
id appears as a literal string is in `permissions/*.toml`, where it's
implicit (the file is *for* this plugin).

## Codegen and the missing guest-js

The engine's CLI runs over the host's plugin set at host-build time:

```
host build
   │
   ▼
nova plugin scan
   │
   │   walks every plugin crate in the host's dependency closure,
   │   finds all #[nova::command], #[nova::event], #[nova::widget],
   │   #[nova::theme] sites and their type signatures
   │
   ▼
emit single nova.plugins.d.ts          ┐
emit single nova.plugins.runtime.ts    │── into the host's bundle
emit merged permission table           ┘
```

Result: from a host TS file:

```ts
import { plugins } from '@nova/sdk';

await plugins.myPlugin.readClipboard();
plugins.myPlugin.onClipboardChanged((evt) => console.log(evt.contents));

// Widgets:
<my-plugin:gauge value={0.6} />
```

The `plugins.myPlugin` namespace exists in TS because the corresponding
crate is in the host's plugin closure — same mechanism as Rust-side
discovery, just emitted into TS instead of mounted at startup.

This eliminates the per-plugin npm package the previous design needed.
There is exactly one moving part on the TS side, and the host owns it.

## Lifecycle

```
host boots
      │
      ▼
nova::App::run()  ─►  iterate plugin inventory, call Plugin::create() on each
      │
      │              (extension impls aren't called here — only the constructor)
      ▼
for each plugin: call Lifecycle::on_load(&ctx) if implemented
      │
      ▼
mount Commands  ──►  IPC dispatcher learns the routing table
mount Events    ──►  event bus learns the typed channels
mount Widgets   ──►  renderer learns the JSX intrinsics
mount Themes    ──►  theme registry merges contributions
mount Menus     ──►  menu model merges contributions
mount Protocols ──►  URL-scheme dispatcher learns the schemes
      │
      ▼
steady state — extension methods are called on demand
      │
      ▼
shutdown → Lifecycle::on_shutdown for each plugin → drop
```

## Threading

Same as before:

* **Renderer thread** — owns Skia. Only `Widgets::paint` runs here. Don't block.
* **Engine runtime** — multi-threaded `tokio`. `Commands`, `Events`,
  `Lifecycle` impls run here.
* **Platform-bound threads** — hidden behind `src/platform/`. Extension
  code never sees them.

## Permissions

Capability resolution is unchanged from the previous design — the engine
checks the host's grants against the permission tags on each `#[nova::command]`
*before* dispatching. The only difference is that permission tag strings
appear in `#[nova::command(permission = "...")]` directly on the trait
methods, instead of in a separate manifest section.
