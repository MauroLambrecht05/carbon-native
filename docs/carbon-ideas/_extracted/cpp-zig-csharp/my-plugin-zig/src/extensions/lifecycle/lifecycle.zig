// =============================================================================
// extensions/lifecycle/lifecycle.zig — Lifecycle extension impl.
//
// Hooks into the engine lifecycle. The engine's comptime validator looks
// for any of these specific function names; absent ones are skipped.
// =============================================================================
const nova = @import("nova");

const Plugin = @import("../../plugin.zig").Plugin;

pub fn on_load(plugin: *Plugin, _: *nova.ext.SetupContext) nova.Task(void) {
    nova.log.info("plugin {s} loaded", .{plugin_options.plugin_id});
    _ = plugin;
    return nova.Task(void).ready({});
}

pub fn on_window_event(_: *Plugin, event: *const nova.ext.lifecycle.WindowEvent) void {
    // Hot path — filter aggressively.
    switch (event.kind) {
        .focus_gained => nova.log.trace("focus gained — clipboard re-poll scheduled", .{}),
        .close_requested => nova.log.debug("close requested", .{}),
        else => {},
    }
}

pub fn on_shutdown(plugin: *Plugin, reason: nova.ext.lifecycle.ShutdownReason) nova.Task(void) {
    _ = plugin;
    nova.log.info("plugin shutting down: {}", .{reason});
    return nova.Task(void).ready({});
}

const plugin_options = @import("plugin_options");
