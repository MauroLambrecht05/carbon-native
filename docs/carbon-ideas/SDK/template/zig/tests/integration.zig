//! Integration tests run against the in-process mock host shipped by
//! the carbon SDK (`carbon.testing.Harness`). Same load/invoke/assert
//! path the real host takes, minus the dlopen — so we get fast,
//! debuggable tests with full type information.
//!
//! `zig build test` runs them all. Filter with the standard
//! `--test-filter` flag.

const std = @import("std");
const testing = std.testing;
const carbon = @import("carbon");
const plugin = @import("plugin");
const build_info = @import("build_info");

fn harness(allocator: std.mem.Allocator) !carbon.testing.Harness {
    return carbon.testing.Harness.builder(allocator)
        .forPlugin(build_info.name)
        .withManifestAt("plugin.toml")
        .withEntry(@import("../src/main.zig").carbon_plugin_entry)
        .grantAllDeclaredPermissions()
        .build();
}

test "ready event fires on load" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    const evt = try h.nextEvent("ready", 100 * std.time.ns_per_ms);
    try testing.expectEqualStrings(build_info.name, evt.get("plugin").?.string);
    try testing.expectEqualStrings(build_info.version, evt.get("version").?.string);
}

test "ping returns pong" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    const reply = try h.invoke("ping", .{});
    try testing.expectEqualStrings("pong", reply.get("message").?.string);
    try testing.expect(reply.get("calls").?.integer >= 1);
}

test "ping increments call counter" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    const r1 = try h.invoke("ping", .{});
    const r2 = try h.invoke("ping", .{});
    try testing.expectEqual(
        @as(i64, 1),
        r2.get("calls").?.integer - r1.get("calls").?.integer,
    );
}

test "echo round trip" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    const reply = try h.invoke("echo", .{ .message = "héllo" });
    try testing.expectEqualStrings("héllo", reply.get("message").?.string);
    // Char count, not byte count — important for users measuring
    // string length the way humans do.
    try testing.expectEqual(@as(i64, 5), reply.get("length").?.integer);
    try testing.expectEqualStrings("hello", reply.get("greeting").?.string);
}

test "echo rejects empty message with structured error" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    const result = h.invoke("echo", .{ .message = "" });
    const err = try testing.expectError(carbon.testing.InvokeError.Failed, result);
    try testing.expectEqualStrings("bad_args", err.kind);
}

test "unknown command replies not_found" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    const result = h.invoke("nope", .{});
    const err = try testing.expectError(carbon.testing.InvokeError.Failed, result);
    try testing.expectEqualStrings("not_found", err.kind);
}

test "config greeting round trips through echo" {
    var h = try carbon.testing.Harness.builder(testing.allocator)
        .forPlugin(build_info.name)
        .withManifestAt("plugin.toml")
        .withEntry(@import("../src/main.zig").carbon_plugin_entry)
        .withConfig(.{ .greeting = "howdy" })
        .grantAllDeclaredPermissions()
        .build();
    defer h.deinit();

    const reply = try h.invoke("echo", .{ .message = "x" });
    try testing.expectEqualStrings("howdy", reply.get("greeting").?.string);
}

test "hot reload preserves call counter via Persist" {
    var h = try harness(testing.allocator);
    defer h.deinit();

    _ = try h.invoke("ping", .{});
    _ = try h.invoke("ping", .{});
    _ = try h.invoke("ping", .{});

    try h.simulateHotReload();

    const reply = try h.invoke("ping", .{});
    try testing.expectEqual(@as(i64, 4), reply.get("calls").?.integer);
}
