// =============================================================================
// Extensions/Themes/Themes.cs — Themes extension impl.
//
// Each [NovaTheme] references a JSON file under assets/themes/. The engine
// merges every plugin's themes into a single registry at host-build time.
// =============================================================================
using Nova.Ext;

namespace MyPlugin.Extensions.Themes;

[NovaExtension(typeof(Plugin))]
public sealed class Themes : IThemes
{
    [NovaTheme(Name = "Solarized Dark",  Path = "solarized-dark.json")]
    public static void DeclareSolarizedDark() { }

    [NovaTheme(Name = "Solarized Light", Path = "solarized-light.json")]
    public static void DeclareSolarizedLight() { }
}
