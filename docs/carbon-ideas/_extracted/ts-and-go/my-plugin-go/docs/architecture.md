# Architecture (Go)

Go-specific notes on top of the cross-language design.

## Identity

Go has two name worlds: import paths (kebab-case OK) and package
identifiers (no hyphens). The scaffold splits the difference:

* **Folder name = `my-plugin`** — canonical id, what the engine sees.
* **`go.mod` module path's last segment = `my-plugin`** — `go generate`
  asserts this matches the folder.
* **Top-level package identifier = `myplugin`** — same string with
  hyphens stripped, because Go forbids them in identifiers.
* **`PluginID` const** — written by `go generate` into
  `pluginid_generated.go`, holds `"my-plugin"`. Source files reference
  this const, never the literal.

The string literal `"my-plugin"` appears exactly twice in the tree:
in `go.mod`'s module path and in the generated identity file. Renaming
the folder + running `go generate ./...` fixes everything.

## Extension-point inheritance via structural interfaces

Go interfaces are structural. The engine exports each extension point
as an interface in `nova/ext`, and a plugin satisfies one by simply
having the right methods on the right type:

```go
type Commands interface {
    NovaCommandsMarker()  // marker prevents accidental satisfaction
}
```

Marker methods are intentional: without them, *any* struct with a single
method could be mistaken for an extension impl. They cost one line per
extension and prevent footguns at no runtime cost.

## Discovery via init()

Each `extensions/<name>/<name>.go` declares a `func init()` that calls
`ext.RegisterCommands(...)` / `ext.RegisterEvents(...)` / etc. Go runs
`init()` automatically when a package is loaded.

Loading happens via `import`. The top-level `plugin.go` underscore-imports
every extension package:

```go
import (
    _ "example.com/plugins/my-plugin/extensions/commands"
    _ "example.com/plugins/my-plugin/extensions/events"
    // ...
)
```

The host's main package imports the top-level package, which transitively
pulls each extension into the build. Removing an extension from the build
is removing one underscore import.

This is the Go equivalent of Rust's `inventory` crate, C++'s static-init
sections, and TypeScript's side-effect imports — the same idea, mediated
by the Go toolchain's package initialization order.

## Why a separate `nova.toml`

`go.mod` is intentionally minimal and has no extension mechanism for
arbitrary metadata. The `[package.metadata.nova]` block we use in Rust
doesn't exist here. So engine config (engine version, ABI, platforms,
permissions) lives in a sidecar `nova.toml` instead.

`nova plugin scan` reads `go.mod` for the id and `nova.toml` for
everything else.

## Concurrency

Go's runtime uses M:N goroutines on top of a thread pool. The engine
schedules extension calls onto its own bounded pool to keep one pathological
goroutine from starving others. Inside an extension method, you can
`go ...` freely; the engine's `context.Context` carries cancellation
through.

`Widget.Paint` runs on the renderer thread (a single OS thread the
engine pins via `runtime.LockOSThread`). Don't goroutine-spawn from
inside `Paint` — anything that returns to the caller will move you off
the renderer thread.

## Codegen

`nova plugin scan` uses Go's `go/ast` and `go/types` packages to walk
each plugin module, harvest registration calls (`ext.RegisterCommands`,
etc.) and method signatures, and emit the host's `nova.plugins.d.ts`
plus the merged permission table. The scan is hermetic — it imports
each plugin's packages without running them, so init() side effects
are recorded but not executed.

The `pluginid_generated.go` step is a separate, plugin-local thing run
by `go generate`. It's not part of the host scan.
