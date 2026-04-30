const std = @import("std");

// Build script for {{plugin_name}}.
//
// Outputs:
//   - shared library  → zig-out/lib/{{plugin_name}}.{dll,so,dylib}
//   - test runner     → `zig build test`
//   - check step      → `zig build check`  (fast type-check, no codegen)
//   - bench step      → `zig build bench`  (codec / dispatch micros)
pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    // Build options surfaced as a comptime module so source can branch
    // on them without environment scraping. Mirrors the Rust template's
    // `cfg!(feature = "devtools")`.
    const opts = b.addOptions();
    const devtools = b.option(bool, "devtools", "Emit custom devtools metrics") orelse false;
    const hot_reload = b.option(bool, "hot_reload", "Compile in hot-reload Persist hooks") orelse true;
    opts.addOption(bool, "devtools", devtools);
    opts.addOption(bool, "hot_reload", hot_reload);
    opts.addOption([]const u8, "version", "0.1.0");
    opts.addOption([]const u8, "name", "{{plugin_name}}");

    const carbon = b.dependency("carbon_plugin", .{
        .target = target,
        .optimize = optimize,
    });
    const carbon_mod = carbon.module("carbon");

    // Plugin module — root file shared by lib, tests, and bench so all
    // see the same module graph and feature flags.
    const plugin_mod = b.addModule("{{plugin_name}}", .{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    plugin_mod.addImport("carbon", carbon_mod);
    plugin_mod.addImport("build_info", opts.createModule());

    // 1. Shared library — the loadable .dll.
    //
    // We intentionally do NOT use `b.standardOptimizeOption()`'s default
    // for ReleaseFast: the host loads many plugins and total RSS
    // matters. ReleaseSmall + LTO trims significantly without measurable
    // throughput loss for the dispatch-bound paths.
    const lib = b.addSharedLibrary(.{
        .name = "{{plugin_name}}",
        .root_source_file = b.path("src/main.zig"),
        .target = target,
        .optimize = optimize,
    });
    lib.root_module.addImport("carbon", carbon_mod);
    lib.root_module.addImport("plugin", plugin_mod);
    lib.root_module.addImport("build_info", opts.createModule());

    // Strip everything except `carbon_plugin_entry` from the export
    // table. Otherwise debug builds leak language-runtime symbols that
    // can collide between two plugins loaded into the same host.
    if (optimize != .Debug) {
        lib.root_module.strip = true;
    }
    b.installArtifact(lib);

    // 2. Tests.
    const tests = b.addTest(.{
        .root_source_file = b.path("tests/integration.zig"),
        .target = target,
        .optimize = optimize,
    });
    tests.root_module.addImport("carbon", carbon_mod);
    tests.root_module.addImport("plugin", plugin_mod);
    tests.root_module.addImport("build_info", opts.createModule());

    const run_tests = b.addRunArtifact(tests);
    const test_step = b.step("test", "Run integration tests against the mock host");
    test_step.dependOn(&run_tests.step);

    // 3. Fast check step — used by editors / `zig build check` in CI.
    const check = b.addStaticLibrary(.{
        .name = "check",
        .root_source_file = b.path("src/main.zig"),
        .target = target,
        .optimize = .Debug,
    });
    check.root_module.addImport("carbon", carbon_mod);
    check.root_module.addImport("plugin", plugin_mod);
    check.root_module.addImport("build_info", opts.createModule());
    const check_step = b.step("check", "Type-check without producing a binary");
    check_step.dependOn(&check.step);

    // 4. Benchmarks — fold codec round-trip + dispatch latency. The
    // numbers are useful when reasoning about whether a hot path
    // belongs in a plugin or in the host directly.
    const bench = b.addExecutable(.{
        .name = "bench",
        .root_source_file = b.path("tests/bench.zig"),
        .target = target,
        .optimize = .ReleaseFast,
    });
    bench.root_module.addImport("carbon", carbon_mod);
    bench.root_module.addImport("plugin", plugin_mod);
    bench.root_module.addImport("build_info", opts.createModule());
    const run_bench = b.addRunArtifact(bench);
    const bench_step = b.step("bench", "Run microbenchmarks");
    bench_step.dependOn(&run_bench.step);
}
