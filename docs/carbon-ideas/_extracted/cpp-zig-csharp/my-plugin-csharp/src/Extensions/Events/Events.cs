// =============================================================================
// Extensions/Events/Events.cs — Events extension impl.
//
// Declarative. Actual emission happens from inside command handlers via
// `Window.EmitAsync`. Declaring an event here gives the engine the
// payload type, the event name, and a codegen anchor for the host's TS
// surface.
// =============================================================================
using Nova.Ext;

namespace MyPlugin.Extensions.Events;

[NovaExtension(typeof(Plugin))]
public sealed class Events : IEvents
{
    [NovaEvent("clipboard:changed", typeof(ClipboardChanged))]
    public static void DeclareClipboardChanged() { }
}
