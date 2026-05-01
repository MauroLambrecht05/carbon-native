# Architecture (Zig)

Zig-specific notes on top of the cross-language design.

## Identity

Zig has no equivalent of Rust's `env!("CARGO_PKG_NAME")` or C++'s
`configure_file`, but its build script has full filesystem access:

1. `build.zig` reads `std.fs.path.basename(b.build_root.path)`.
2. It asserts the value matches `.name` in `build.zig.zon`. Mismatch =
   panic at configure time.
3. The id is exposed to source code as a build option module
   (`@import("plugin_options").plugin_id`).

The id is therefore typed exactly twice: once in the folder name on disk,
once in the `.zon`. The build script keeps them in sync.

## Extension-point inheritance via comptime reflection

Zig has no traits or interfaces. The engine's "extension points" are
**comptime validators** — functions that take a candidate type and emit
either a vtable or a compile error.

```zig
// inside the engine
pub const Commands = struct {
    pub fn validate(comptime ImplFile: type) Vtable {
        // walk the file's decls, find functions, build dispatch table
    }
};
```

`nova.declarePlugin(Plugin, extensions)` walks the `extensions` namespace
declared in `src/main.zig`, looks up the corresponding validator for each
field name, and runs it. Result: a fully-typed plugin definition built at
comptime.

This is why each extension folder's file holds plain `pub fn`s and `pub
const`s rather than `impl` blocks — the engine's validator is the
"interface", and matching it is duck-typed at comptime.

## Discovery

The `pub const plugin = nova.declarePlugin(...)` line in `main.zig` is
what makes the plugin visible. Importing `main.zig` (or anything that
re-exports from it) pulls the registration into the host binary.

There is no inventory crate or static-init equivalent — the host's
`build.zig` adds the plugin module to the host executable, and Zig's
import graph resolves to the registration. If a plugin isn't in the host's
import graph, it isn't in the build, period.

## Async

The engine ships a `nova.Task(T)` type — a coroutine equivalent of Rust's
`Future`. Zig 0.11+ implements async via stackless coroutines; functions
returning `nova.Task(T)` get the same dispatch treatment as Rust's `async
fn`. The runtime is multi-threaded; nothing in the plugin runs on the
renderer thread except `paint`.

## Codegen

`nova plugin scan` walks the comptime AST of every plugin's `main.zig`
through Zig's `@compileLog`-style reflection, harvests the `permissions`
maps, the `events` lists, and the `widgets` lists, and emits the host's
`nova.plugins.d.ts`. The scan runs at host configure time; results are
checked into the host's build output, never into the plugin scaffold.

## Why each extension is one file, not a folder full

In Rust each extension's `mod.rs` could pull in helper modules
(`commands/clipboard.rs` was an example). The Zig scaffold collapses each
extension to a single `.zig` file because Zig's `@import` returns a struct
and its conventions favor terse top-level files. If a single extension
grows large, split it into submodules and re-export from the canonical
`commands.zig` etc. — the engine validator only inspects the canonical
file.

## Threading

Same as the rest:

* **Renderer thread** — owns Skia, runs `Widget.paint`.
* **Engine runtime** — multi-threaded; `Commands`, `Events`, `Lifecycle`
  run here.
* **Platform-bound threads** — owned by `src/platform/<os>.zig`.
