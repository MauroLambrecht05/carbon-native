// =============================================================================
// Extensions/Menus/Menus.cs — Menus extension impl.
// =============================================================================
using Nova.Ext;
using Nova.Ext.Menu;

namespace MyPlugin.Extensions.Menus;

[NovaExtension(typeof(Plugin))]
public sealed class Menus : IMenus
{
    public MenuItem[] Contributions() => new[]
    {
        new MenuItem
        {
            Id       = "clipboard.read",
            Title    = "Read Clipboard",
            Command  = $"{PluginInfo.Id}.readClipboard",
            Location = Location.AppMenu("Edit"),
            Group    = "clipboard",
            Order    = 10,
        },
        new MenuItem
        {
            Id       = "clipboard.paste-as",
            Title    = "Paste As\u2026",
            Command  = $"{PluginInfo.Id}.writeClipboard",
            Location = Location.ContextMenu("editor.text"),
            When     = "editorHasSelection",
        },
    };
}
