# 06 — Devtools Integration

The Carbon devtools panel is a tab in the host window (toggled with
`F12` in dev builds). Plugins surface three kinds of data into it:

1. **Metrics** — counters, gauges, histograms.
2. **Logs / traces** — structured records with span IDs.
3. **Custom panels** — bespoke UI (rare; via the `devtools.panel` capability).

## 1. Metrics

Three built-in instrument shapes, all named with a dotted hierarchy
under the plugin's namespace:

| Shape       | API                             | Aggregation in panel                |
|-------------|---------------------------------|-------------------------------------|
| Counter     | `cx.metrics.counter(name).inc(n)` | Sum per second, rendered as line   |
| Gauge       | `cx.metrics.gauge(name).set(v)`   | Latest value, rendered as number   |
| Histogram   | `cx.metrics.histogram(name).observe(v)` | p50/p95/p99, rendered as heatmap |

Names look like:

```
sysinfo.commands.invoked.total          # counter
sysinfo.handles.live                     # gauge
sysinfo.commands.duration_ms             # histogram
```

The SDK *automatically* emits:

- `<plugin>.commands.invoked.total{cmd="<name>",result="ok|err"}`
- `<plugin>.commands.duration_ms{cmd="<name>"}`
- `<plugin>.events.emitted.total{ev="<name>"}`
- `<plugin>.events.dropped.total{ev="<name>"}`
- `<plugin>.handles.live{type="<tag>"}`
- `<plugin>.handles.allocated.total`
- `<plugin>.handles.released.total`

You don't have to instrument routine paths.

### Cardinality

A label set with unbounded cardinality (e.g. `path` of every fs op) will
explode the host's metric store. The SDK enforces a 256-distinct-label
cap per name and drops new labels with a one-time warning. This catches
the most common bug: emitting per-user-id as a label.

## 2. Logs and tracing

The SDK installs a `tracing` subscriber (Rust) / a `std.log` handler
(Zig) at load time. Every `info!` / `debug!` / `error!` becomes a wire
`Log` frame with:

```msgpack
{
  "ts":      <i64 unix-millis>,
  "plugin":  "<name>",
  "level":   "trace" | "debug" | "info" | "warn" | "error",
  "target":  "<rust module>" | "<zig source line>",
  "message": "...",
  "fields":  { "k": v, ... },   // structured fields
  "span":    "<id | null>",
  "parent":  "<id | null>"
}
```

Spans wrap commands automatically. A `#[command] fn watch_dir` call
opens a span named `cmd.watch_dir` with attributes `cmd_id`, `plugin`,
`addr`. Anything you log inside (or any nested span) gets the parent
ID, so devtools can render a flame chart.

You can opt into custom spans:

```rust
let span = tracing::info_span!("decode_image", path = %path).entered();
// ... work ...
drop(span);
```

In Zig:

```zig
var span = cx.span("decode_image", .{ .path = path });
defer span.end();
```

### Log levels at runtime

The host filters by level *before* serialising. The default is `info`;
`carbon dev --log <plugin>=debug` raises the filter for one plugin.
Filter changes take effect on the next log; no reload needed.

## 3. Custom panels (advanced)

A plugin with `devtools.panel` capability may register a panel:

```rust
#[entry]
fn init(cx: &mut Context) -> Result<()> {
    if let Some(panel) = cx.capabilities().devtools_panel {
        cx.register_panel(&panel, Panel {
            id: "sysinfo.processes",
            title: "Processes",
            render: render_panel,   // an ordinary command that returns a small TS bundle
        })?;
    }
    Ok(())
}
```

The panel's `render` is a regular command; the devtools host calls it
on a 1Hz tick (configurable) and renders the returned value in a
predefined widget set: `Table`, `Sparkline`, `Tree`, `KeyValueGrid`.
There is **no** custom HTML or JS — the widget set is closed and
typed. This keeps panels safe (no XSS) and keeps the devtools panel a
single TS bundle that doesn't need to load arbitrary code.

```rust
#[command]
fn render_panel(_call: &Call) -> Result<DevtoolsPanelData> {
    Ok(DevtoolsPanelData::Table(Table {
        columns: vec!["pid", "cpu%", "rss"],
        rows: process_list().map(|p| row![p.pid, p.cpu, p.rss]).collect(),
    }))
}
```

## 4. The devtools wire

Devtools is itself a TS bundle. It uses the regular IPC protocol with
a few extra channels reserved by the host:

| Channel                   | Direction        | Use                                  |
|---------------------------|------------------|--------------------------------------|
| `__carbon::log`           | host → tools     | Log frames                           |
| `__carbon::metrics::tick` | host → tools     | Per-second metric snapshots          |
| `__carbon::handles`       | host → tools     | Diff of live handles                 |
| `__carbon::ipc::trace`    | host → tools     | (with `--trace-ipc`) every frame     |

Plugins do not write to `__carbon::*`. They write to their own channels;
the host re-broadcasts to devtools.

## 5. Production builds

In `carbon build` (release):

- Counters / gauges / histograms still increment but the export is
  off by default. Re-enable with `--devtools-prod`.
- Logs at `debug` and `trace` are compile-time stripped (Rust:
  `#[cfg(not(release))]` gating in `tracing`'s macro path; Zig: a
  comptime check on `std.builtin.mode`).
- Custom panels are still registered but not rendered (no devtools UI
  in release).

## 6. Why a closed widget set for panels?

Considered:

- **Arbitrary HTML** — an XSS vector and a maintenance burden the
  devtools team would never sign off on.
- **A small ReactDOM-like shim** — duplicates the framework's job.
- **A typed widget set** ✓ — discoverable in the IDE, easy to extend,
  every panel has the same affordances.

The widget set is documented in the runtime types (`DevtoolsPanelData`).

## 7. Don't reinvent

The metric names listed in §1 are emitted by the SDK whether you ask or
not. Don't *also* manually count command invocations. If you need
something the SDK doesn't already track, add a counter; don't duplicate
existing instrumentation.
