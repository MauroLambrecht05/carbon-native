//! {{plugin_name}} — exported plugin entry.
//!
//! This file owns the FFI boundary. The Carbon host dlopen's the .dll
//! and calls `carbon_plugin_entry` once at load time. Returning a
//! non-zero status aborts loading and the host surfaces the
//! `init_error` field for diagnostics.
//!
//! Everything past the boundary lives in `root.zig` and the modules it
//! re-exports — kept separate so the FFI surface stays grep-able and
//! tests that link the rlib don't go through a C ABI hop.

const std = @import("std");
const carbon = @import("carbon");
const plugin = @import("plugin");
const build_info = @import("build_info");

/// Stable C ABI symbol the host looks up. Don't rename. The Zig SDK
/// uses `callconv(.C)` so the same calling convention applies on every
/// platform we target (System V on Linux/macOS, Microsoft x64 on
/// Windows).
export fn carbon_plugin_entry(
    host: *const carbon.HostV1,
    plugin_out: *carbon.PluginV1,
) callconv(.C) c_int {
    // Negotiate ABI before doing anything else. The host's struct_size
    // tells us how many trailing fields are valid — older hosts simply
    // never reach the new ones.
    if (host.abi_version < build_info.requires_host_abi) {
        plugin_out.init_error = .HostTooOld;
        return -1;
    }

    init(host, plugin_out) catch |err| {
        std.log.err(
            "{{plugin_name}}: init failed: {s}",
            .{@errorName(err)},
        );
        plugin_out.init_error = mapInitError(err);
        return -1;
    };

    return 0;
}

/// Translates an internal Zig error into the wire `CarbonInitError`
/// the host puts in front of the user. Keeping this explicit makes
/// the surface of "things load can fail with" auditable in one place.
fn mapInitError(err: anyerror) carbon.InitError {
    return switch (err) {
        error.OutOfMemory       => .OutOfMemory,
        error.PermissionDenied  => .PermissionDenied,
        error.ConfigInvalid     => .ConfigInvalid,
        error.HostTooOld        => .HostTooOld,
        else                    => .Internal,
    };
}

fn init(host: *const carbon.HostV1, plugin_out: *carbon.PluginV1) !void {
    var cx = try carbon.Context.fromHost(host, plugin_out);

    // 1. Permission negotiation. If a required capability is missing
    //    we refuse to load — degrade gracefully on optionals.
    try plugin.permissions.checkRequired(&cx);

    // 2. Config — host has already validated against the schema in
    //    plugin.toml. We just shape it.
    var cfg = try plugin.Config.fromContext(&cx);
    errdefer cfg.deinit(cx.allocator);

    // 3. State. Try to restore from a hot-reload snapshot first; fall
    //    back to fresh init if we don't find one (or the schema is too
    //    old to read).
    const state = if (build_info.hot_reload) blk: {
        if (try cx.persistedSnapshot(plugin.state.Snapshot)) |snap| {
            std.log.info("{{plugin_name}}: restoring from hot-reload snapshot", .{});
            break :blk try plugin.State.restore(cx.allocator, cfg, snap);
        } else {
            break :blk try plugin.State.create(cx.allocator, cfg);
        }
    } else try plugin.State.create(cx.allocator, cfg);

    try cx.setState(state);

    // 4. Lifecycle hooks. Defaults log; override in state.zig.
    cx.onSuspend(plugin.state.onSuspend);
    cx.onResume(plugin.state.onResume);
    cx.onUnload(plugin.state.onUnload);

    // 5. Commands.
    try plugin.commands.register(&cx);

    std.log.info(
        "{{plugin_name}}: loaded v{s}",
        .{build_info.version},
    );
    try plugin.events.ready(&cx);
}
