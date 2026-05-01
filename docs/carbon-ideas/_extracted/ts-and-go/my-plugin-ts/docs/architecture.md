# Architecture (TypeScript)

TS-specific notes on top of the cross-language design.

## Why TS plugins differ slightly

The host runtime is itself TypeScript on the engine's V8/QuickJS-like
runtime, so TS plugins live in the same address space and the same
runtime as the host. There is no IPC boundary for them — `@command` calls
are direct method invocations dispatched by the engine.

This changes nothing about the *surface*: TS plugins use the same
decorator-based registration as plugins in other languages. The engine's
dispatcher treats them uniformly. The only practical difference: TS
plugins skip JSON serialization for argument and return values, getting
zero-copy passing for plain objects.

## Identity

`scripts/check-identity.mjs` (run as `prebuild`):

1. Reads `package.json#name` and the folder basename.
2. Asserts they're equal — exits non-zero on mismatch.
3. Writes `src/plugin-info.generated.ts` with `PLUGIN_ID` as a const.

Source code imports `PLUGIN_ID` rather than typing the literal. Same
discipline as `nova_plugin_id.h` (C++) and `plugin_options` (Zig).

## Decorators

The scaffold uses **TC39 stage-3 decorators** (TypeScript 5.0+). No
`experimentalDecorators` flag, no `reflect-metadata` package. The
engine's decorator implementations are class- and method-decorators
returning context-aware closures.

`@plugin({ id })` binds the class to the registry entry for this plugin
id. `@extension(Plugin)` declares an extension class scoped to that
plugin. `@command(...)`, `@event(...)`, `@widget(...)`, `@theme(...)`,
`@menus()`, `@protocol(...)`, `@lifecycle(...)` register the decorated
member with the appropriate subsystem.

Decorator side-effects fire on module load. `src/index.ts`'s import
graph determines what's registered. If a folder's file isn't imported,
its extension is invisible to the engine — same property as Zig's
`extensions` namespace and Rust's link-time inventory, just enforced by
ES module resolution instead of by linking.

## Discovery

There is no inventory crate or static-init pattern in TS. Decorators
register synchronously when their containing module is first evaluated.
The host imports `'my-plugin'`, which evaluates `src/index.ts`, which
side-effect-imports each `extensions/<name>/<name>.ts`, which runs the
class decorators that submit to the registry.

`@nova/sdk/ext` exports the registry as a singleton; the engine pulls
it once at startup and mounts each extension on the relevant subsystem.

## Threading

The engine runs TS plugins on the host's main thread by default — Solid's
fine-grained reactivity assumes single-threaded reactive graphs. Heavy
work moves to a worker via `nova.offload(fn)`, which spawns the function
on a worker pool with structured-clone or transferable args.

`Widget.paint` runs on the renderer thread (different from the runtime
thread) — same model as the other languages. The implementation is
internally compiled to native Skia draw calls, so the TS bytecode for
`paint` is harvested by the engine and AOT-compiled at host build time.

## Codegen

`nova plugin scan` reads each plugin's `package.json#nova` block and
walks the TypeScript AST via `ts.createProgram` to harvest decorated
members. Output:

* The host's `nova.plugins.d.ts` aggregating every plugin's surface
  (used by *other* plugins for typed cross-plugin calls).
* The merged permission table.
* JSX type augmentations for every `@widget`-registered widget across
  every plugin in the host's closure.

This plugin's own surface is already typed by its source — the codegen
serves cross-plugin and host-side consumers, not authors of this plugin.
