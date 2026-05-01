// =============================================================================
// Extensions/Widgets/Widgets.cs — Widgets extension impl.
// =============================================================================
using Nova.Ext;

namespace MyPlugin.Extensions.Widgets;

[NovaExtension(typeof(Plugin))]
public sealed class Widgets : IWidgets
{
    [NovaWidget(Tag = "gauge", Impl = typeof(GaugeWidget))]
    public static void DeclareGauge() { }
}
