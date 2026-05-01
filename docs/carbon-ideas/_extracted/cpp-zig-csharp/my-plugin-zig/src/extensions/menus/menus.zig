// =============================================================================
// extensions/menus/menus.zig — Menus extension impl.
// =============================================================================
const nova = @import("nova");

const Plugin = @import("../../plugin.zig").Plugin;

pub fn contributions(plugin: *const Plugin) []const nova.ext.menu.MenuItem {
    _ = plugin;
    // Static items — no plugin state involved here, so the array is comptime
    // and the engine takes a slice.
    return &.{
        .{
            .id       = "clipboard.read",
            .title    = "Read Clipboard",
            .command  = "my-plugin.readClipboard",
            .location = .{ .app_menu = "Edit" },
            .group    = "clipboard",
            .order    = 10,
        },
        .{
            .id       = "clipboard.paste-as",
            .title    = "Paste As\u{2026}",
            .command  = "my-plugin.writeClipboard",
            .location = .{ .context_menu = "editor.text" },
            .when     = "editorHasSelection",
        },
    };
}
