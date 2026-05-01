// =============================================================================
// extensions/protocols/protocols.zig — Protocols extension impl.
// =============================================================================
const nova = @import("nova");

const Plugin = @import("../../plugin.zig").Plugin;

/// Comptime list of schemes this plugin handles. Each entry pairs a scheme
/// name (must be lowercase, kebab-case, prefixed with the plugin id) with
/// a handler function.
pub const protocols = .{
    .{ .scheme = "my-plugin-asset", .handler = handle_asset },
};

fn handle_asset(
    plugin: *Plugin,
    req:    nova.ext.protocol.Request,
) nova.Task(nova.ext.protocol.Response) {
    return nova.spawn(struct {
        fn run(p: *Plugin, r: nova.ext.protocol.Request) !nova.ext.protocol.Response {
            const path  = r.url().path()[1..];   // strip '/'
            const bytes = try p.state.platform.readPackagedAsset(path);
            return nova.ext.protocol.Response.ok(bytes).contentTypeFromPath(path);
        }
    }.run, .{ plugin, req });
}
