// =============================================================================
// Plugin.cs — the [NovaPlugin] type and its State.
//
// The source generator looks for a class annotated with [NovaPlugin] and uses
// its containing assembly to scope extension discovery — every
// [NovaExtension(typeof(Plugin))] in this assembly registers against this
// plugin.
//
// PluginInfo.Id is generated from the .csproj's AssemblyName at build time;
// it is never typed as a string literal anywhere in src/.
// =============================================================================
using System.Threading;
using System.Threading.Tasks;

using Nova;
using Nova.Ext;

namespace MyPlugin;

[NovaPlugin(IdConstant = nameof(PluginInfo.Id))]
public sealed class Plugin : IPlugin
{
    public State State { get; }

    private Plugin(State state) => State = state;

    /// <summary>
    /// Engine-invoked constructor. Runs once on the engine runtime before any
    /// extension method is called.
    /// </summary>
    public static async Task<Plugin> CreateAsync(SetupContext ctx)
    {
        var platform = await Platform.PlatformHandle.InitializeAsync(ctx);
        return new Plugin(new State(platform));
    }
}

/// <summary>
/// Aggregate state owned by the plugin for the entire app lifetime. Locked
/// on access — extension methods can fire concurrently.
/// </summary>
public sealed class State
{
    public Platform.PlatformHandle Platform { get; }

    private readonly object _gate = new();
    private string? _lastClipboard;

    internal State(Platform.PlatformHandle platform) => Platform = platform;

    /// <summary>
    /// Atomically replaces the last-seen clipboard value, returning <c>true</c>
    /// if it changed. Used by command handlers to debounce events.
    /// </summary>
    public bool UpdateLastClipboard(string next)
    {
        lock (_gate)
        {
            if (_lastClipboard == next) return false;
            _lastClipboard = next;
            return true;
        }
    }
}
