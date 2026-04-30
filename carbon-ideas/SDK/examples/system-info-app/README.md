# system-info-app

A Carbon example that exercises the SDK end-to-end:

- A native plugin (`plugins/sysinfo`) written in Rust.
- Permission declaration: `os.info`, `fs.read` for `/proc` (Linux), and
  optional `net.http` for the GeoIP demo.
- A long-lived `Watcher` handle the TS side consumes with `using`.
- Native event subscription on a 1Hz tick.
- A `draw` block rendering a CPU-history sparkline directly to the
  scene graph (DSL output shown alongside the lowered code).

This is the example to crib from when starting a real plugin. The
counter-app demonstrates the runtime in isolation; this one shows
where each piece of the SDK actually lands in production code.

## Run

```sh
cd SDK/examples/system-info-app
npm install
carbon dev
```

Press `F12` to open devtools and look at the `Processes` panel
(registered via the `devtools.panel` capability).

## What to read first

- `carbon.config.ts` — how the plugin is registered and what
  permissions are granted.
- `plugins/sysinfo/plugin.toml` — manifest with declared capabilities.
- `plugins/sysinfo/src/commands/watch.rs` — the `Watcher` handle.
- `src/components/CpuGraph.tsx` — the `draw` block (lowered output
  with the original DSL in a comment).

## Cross-platform notes

The plugin reads `/proc` on Linux, `sysctl` via `libc` on macOS, and
NT performance counters on Windows. The TS surface is identical; the
plugin's `commands/sample.rs` branches on `cfg!(target_os = ...)`.

The Windows branch is stubbed with synthetic data so the example runs
on every platform out of the box; replace with `pdh` calls for real
numbers.
