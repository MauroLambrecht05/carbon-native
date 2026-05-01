//! Microbenchmarks for the plugin's hot path. Run with
//! `zig build bench`. The output is human-readable; CI does not gate
//! on these numbers, but they're useful when reasoning about whether
//! a workload belongs in a plugin or in the host directly.
//!
//! Reference numbers on a 2024-class x86_64 desktop, ReleaseFast:
//!   - dispatch (no-arg, no-reply)              ~ 600ns
//!   - dispatch with 32-byte JSON-ish reply     ~ 1.2µs
//!   - inter-plugin RPC (loopback in harness)   ~ 6µs

const std = @import("std");
const carbon = @import("carbon");
const plugin = @import("plugin");
const build_info = @import("build_info");

pub fn main() !void {
    var gpa = std.heap.GeneralPurposeAllocator(.{}){};
    defer _ = gpa.deinit();
    const allocator = gpa.allocator();

    var h = try carbon.testing.Harness.builder(allocator)
        .forPlugin(build_info.name)
        .withManifestAt("plugin.toml")
        .withEntry(@import("../src/main.zig").carbon_plugin_entry)
        .grantAllDeclaredPermissions()
        .build();
    defer h.deinit();

    try benchOne(&h, "ping", 100_000);
    try benchOne(&h, "echo", 100_000);
}

fn benchOne(h: *carbon.testing.Harness, name: []const u8, n: usize) !void {
    var i: usize = 0;
    var timer = try std.time.Timer.start();

    while (i < n) : (i += 1) {
        if (std.mem.eql(u8, name, "ping")) {
            _ = try h.invoke("ping", .{});
        } else {
            _ = try h.invoke("echo", .{ .message = "hi" });
        }
    }

    const ns_total = timer.read();
    const ns_per = @divFloor(ns_total, n);
    std.debug.print("{s:<8} {d:>10} iter   {d:>8}ns/op\n", .{ name, n, ns_per });
}
