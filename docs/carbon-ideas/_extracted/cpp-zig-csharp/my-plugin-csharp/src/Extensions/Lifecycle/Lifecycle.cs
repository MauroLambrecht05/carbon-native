// =============================================================================
// Extensions/Lifecycle/Lifecycle.cs — Lifecycle extension impl.
//
// Hooks into the engine lifecycle. Implement only the methods you need;
// every method has a do-nothing default. Lifecycle is the only place
// engine-internal events flow into the plugin without going through ICommands.
// =============================================================================
using System.Threading.Tasks;

using Microsoft.Extensions.Logging;

using Nova.Ext;
using Nova.Ext.Lifecycle;

namespace MyPlugin.Extensions.Lifecycle;

[NovaExtension(typeof(Plugin))]
public sealed class Lifecycle : ILifecycle
{
    private readonly Plugin _plugin;
    private readonly ILogger<Lifecycle> _log;

    public Lifecycle(Plugin plugin, ILogger<Lifecycle> log)
        => (_plugin, _log) = (plugin, log);

    public Task OnLoadAsync(SetupContext ctx)
    {
        _log.LogInformation("plugin {Id} loaded", PluginInfo.Id);
        return Task.CompletedTask;
    }

    // Hot path — filter aggressively.
    public void OnWindowEvent(WindowEvent evt)
    {
        switch (evt.Kind)
        {
            case WindowEventKind.FocusGained:
                _log.LogTrace("focus gained — clipboard re-poll scheduled");
                break;
            case WindowEventKind.CloseRequested:
                _log.LogDebug("close requested");
                break;
        }
    }

    public Task OnShutdownAsync(ShutdownReason reason)
    {
        _log.LogInformation("plugin {Id} shutting down: {Reason}", PluginInfo.Id, reason);
        return Task.CompletedTask;
    }
}
