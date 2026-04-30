# Architecture (C#)

C#-specific notes on top of the cross-language design.

## Identity

C# has both a kebab-case package world (NuGet, repo names) and a Pascal-
case symbol world (namespaces, types). The scaffold treats kebab-case as
canonical:

* **Folder on disk = `my-plugin`** — canonical id.
* **`<AssemblyName>` = `MSBuildProjectName`** — derived from the .csproj
  filename, which matches the folder. NuGet allows hyphens.
* **`<PackageId>` = `<AssemblyName>`** — same string.
* **`<RootNamespace> = MyPlugin`** — set explicitly in the csproj. The
  Pascal-cased translation of the kebab-case id, used everywhere
  `namespace`/`using` appears in `.cs` files.
* **`PluginInfo.Id` const** — written by the `GenerateNovaPluginInfo`
  msbuild target into `obj/PluginInfo.g.cs`. Source files reference the
  const, never the literal.

The string literal `"my-plugin"` appears in the tree exactly *once* —
in the csproj filename. Renaming the folder + renaming the csproj is the
whole rename procedure; the namespace stays out of date until you also
update `<RootNamespace>` and run a Roslyn rename across the source.

## Extension-point inheritance via interfaces

The engine exports each extension point as an interface in `Nova.Ext`:

```csharp
namespace Nova.Ext {
    public interface ICommands  { /* marker; method-attributed */ }
    public interface IEvents    { /* declarative; payloads */ }
    public interface IWidgets   { /* renderer contributions */ }
    public interface IThemes    { /* theme contributions */ }
    public interface IMenus     { MenuItem[] Contributions(); }
    public interface IProtocols { /* custom URL schemes */ }
    public interface ILifecycle { /* engine lifecycle hooks */ }
}
```

A plugin fills an extension point by **defining a class scoped to its
folder** that implements the relevant interface and is annotated with
`[NovaExtension(typeof(Plugin))]`. Constructor injection: the source
generator passes the owning `Plugin` instance to every extension class
when the engine instantiates it.

```
Nova.Ext.ICommands  ──►  src/Extensions/Commands/Commands.cs
Nova.Ext.IEvents    ──►  src/Extensions/Events/Events.cs
Nova.Ext.IWidgets   ──►  src/Extensions/Widgets/Widgets.cs
Nova.Ext.IThemes    ──►  src/Extensions/Themes/Themes.cs
Nova.Ext.IMenus     ──►  src/Extensions/Menus/Menus.cs
Nova.Ext.IProtocols ──►  src/Extensions/Protocols/Protocols.cs
Nova.Ext.ILifecycle ──►  src/Extensions/Lifecycle/Lifecycle.cs
```

A plugin that doesn't fill some point omits the folder. The source
generator simply emits no record for it.

## Discovery via Roslyn source generators

`Nova.SourceGen` (referenced in the csproj as an `Analyzer`) scans every
type in the compilation, finds `[NovaExtension(typeof(Plugin))]`-
annotated classes, and emits two things at build time:

1. **A registration table** — a generated class listing every extension
   for every plugin in the assembly.
2. **A module initializer** — `[ModuleInitializer]` (C# 9+) method that
   submits the table to `Nova.Ext.Registry` the first time the assembly
   is touched at runtime.

This is the C# equivalent of Rust's `inventory` crate, C++'s static-init
sections, Zig's `declarePlugin`, TS's side-effect imports, and Go's
`init()`. Same idea, executed by a Roslyn analyzer instead of a linker.

If the generator can't statically resolve a referenced permission string
(e.g. typo in `[NovaCommand(Permission = "alow-read")]`), the build
fails with a diagnostic pointing at the offending attribute.

## Async

Every `[NovaCommand]` returning `Task` or `Task<T>` is dispatched on the
engine runtime — never the renderer thread. The engine uses
`ConfigureAwait(false)` internally, but extension code should also avoid
captured synchronization contexts since it never runs on a UI thread
in the WPF/WinForms sense.

`Widget.Paint` runs on the renderer thread (a single OS thread the
engine pins). Don't `await` from inside `Paint` — anything that yields
will move you off the renderer thread.

## Codegen for the host TS surface

`nova plugin scan` invokes the Roslyn workspace API to load each plugin
project, harvest `[NovaCommand]` / `[NovaEvent]` / `[NovaWidget]` /
`[NovaTheme]` annotations and their type info, and emit the host's
single `nova.plugins.d.ts` covering every plugin in the host's project
graph. Per-plugin TS bindings don't exist — same architecture as the
other languages.

## `var _gate = new()` and friends

The scaffold uses C# 12 syntax (collection expressions, primary
constructors, target-typed `new()`) heavily. Pin `<LangVersion>latest`
in the csproj and rely on the `net8.0` target.
