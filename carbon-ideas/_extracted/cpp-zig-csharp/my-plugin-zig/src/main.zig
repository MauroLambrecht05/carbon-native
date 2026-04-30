// =============================================================================
// main.zig — plugin entry.
//
// Three things happen here:
//
//   1. The `Plugin` struct (state container) is re-exported from plugin.zig.
//   2. The `extensions` struct lists every extension point this plugin fills.
//      Each `pub const <name> = @import("extensions/<name>/<name>.zig")` line
//      contributes one extension. Adding an extension is adding one line;
//      removing one is removing one line.
//   3. `nova.declarePlugin(Plugin, extensions)` walks the namespace at
//      comptime, validates each extension's struct against the engine's
//      interface, builds the static vtable, and registers the plugin
//      globally so the host pulls it in at link time.
//
// The plugin id is read from `plugin_options.plugin_id`, which is set by
// build.zig from the folder name.
// =============================================================================
const std  = @import("std");
const nova = @import("nova");

pub const Plugin = @import("plugin.zig").Plugin;

/// Namespace of extension points this plugin fills.
///
/// Order matters only for documentation — the engine reads them in
/// declaration order. Comment out a line to disable an extension without
/// deleting the folder.
pub const extensions = struct {
    pub const commands  = @import("extensions/commands/commands.zig");
    pub const events    = @import("extensions/events/events.zig");
    pub const widgets   = @import("extensions/widgets/widgets.zig");
    pub const themes    = @import("extensions/themes/themes.zig");
    pub const menus     = @import("extensions/menus/menus.zig");
    pub const protocols = @import("extensions/protocols/protocols.zig");
    pub const lifecycle = @import("extensions/lifecycle/lifecycle.zig");
};

/// `declarePlugin` is comptime; the result is a `nova.PluginRegistration`
/// that registers globally as a side effect of being referenced by the
/// host's import graph.
pub const plugin = nova.declarePlugin(Plugin, extensions);

// Sanity check: id matches the folder, period.
comptime {
    const opts = @import("plugin_options");
    if (!std.mem.eql(u8, plugin.id, opts.plugin_id)) {
        @compileError("plugin id mismatch — declarePlugin should derive from plugin_options");
    }
}
