// =============================================================================
// build.zig — Zig build script for `my-plugin`.
//
// Identity model:
//   folder on disk ──┐
//                    │
//   .name in .zon  ──┼── must match. Asserted in build().
//                    │
//   plugin id      ──┘   exposed as a build option, read at comptime by
//                        src/main.zig via @import("plugin_options").
//
// There is no string literal of the plugin id anywhere in src/.
// =============================================================================
const std = @import("std");

pub fn build(b: *std.Build) void {
    // ── Identity: folder name == .name ===========================================
    const folder = std.fs.path.basename(b.build_root.path orelse ".");
    const zon = @import("build.zig.zon");
    if (!std.mem.eql(u8, folder, zon.name)) {
        std.debug.panic(
            "plugin folder ({s}) does not match build.zig.zon .name ({s}); " ++
            "either rename the folder or update the .zon",
            .{ folder, zon.name },
        );
    }
    const plugin_id = folder;

    // ── Build target =============================================================
    const target   = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    // Plugin metadata exposed to source via @import("plugin_options").
    const opts = b.addOptions();
    opts.addOption([]const u8, "plugin_id",      plugin_id);
    opts.addOption([]const u8, "plugin_version", zon.version);
    opts.addOption(u32,         "abi",            1);

    // Engine framework dependency. Pulled by build.zig.zon.
    const nova = b.dependency("nova", .{ .target = target, .optimize = optimize });

    const lib = b.addStaticLibrary(.{
        .name             = plugin_id,
        .root_source_file = b.path("src/main.zig"),
        .target           = target,
        .optimize         = optimize,
    });
    lib.root_module.addImport("nova",            nova.module("framework"));
    lib.root_module.addImport("plugin_options",  opts.createModule());

    // The widgets extension is gated behind the folder's existence so plugins
    // that don't use it don't pull in the Skia dep.
    if (b.build_root.handle.access("src/extensions/widgets", .{})) |_| {
        lib.root_module.addImport("nova-skia", nova.module("skia"));
    } else |_| {}

    b.installArtifact(lib);

    // ── nova plugin metadata =====================================================
    // Read by `nova plugin scan` at host-build time. Mirrors the C++/Rust
    // [package.metadata.nova] block.
    nova.builder.registerPlugin(b, .{
        .id              = plugin_id,
        .engine_version  = "^0.1",
        .abi             = 1,
        .platforms       = &.{ .linux, .macos, .windows },
        .permission_sets = &.{ "permissions/default.toml", "permissions/allow-all.toml" },
        .assets          = .{ .themes = "assets/themes", .icons = "assets/icons" },
    });

    // ── Tests ====================================================================
    const tests = b.addTest(.{
        .root_source_file = b.path("tests/integration.zig"),
        .target           = target,
        .optimize         = optimize,
    });
    tests.root_module.addImport("my-plugin", &lib.root_module);
    tests.root_module.addImport("nova",      nova.module("framework"));
    const run_tests = b.addRunArtifact(tests);
    b.step("test", "Run integration tests").dependOn(&run_tests.step);
}
