// =============================================================================
// tests/integration.zig — integration tests against the headless harness.
// =============================================================================
const std  = @import("std");
const nova = @import("nova");

// Pulling the plugin in pulls its registration into the test binary too.
const _    = @import("my-plugin");

test "ping round-trips" {
    var app = try nova.testing.TestApp.builder().build();
    defer app.deinit();

    const echoed = try app.invoke([]const u8, "my-plugin.ping", .{ .message = "hi" });
    try std.testing.expectEqualStrings("hi", echoed);
}

test "read without permission is denied" {
    var app = try nova.testing.TestApp.builder().build();
    defer app.deinit();

    const result = app.invoke([]u8, "my-plugin.readClipboard", .{});
    try std.testing.expectError(nova.Error.PermissionDenied, result);
}

test "extension inventory finds every implemented point" {
    var app = try nova.testing.TestApp.builder().build();
    defer app.deinit();

    const mounted = app.mountedExtensionPoints("my-plugin");
    const want = [_][]const u8{
        "commands", "events", "lifecycle", "menus",
        "protocols", "themes", "widgets",
    };
    try std.testing.expectEqual(want.len, mounted.len);
    for (want) |w| {
        var found = false;
        for (mounted) |m| if (std.mem.eql(u8, m, w)) { found = true; break; };
        try std.testing.expect(found);
    }
}
