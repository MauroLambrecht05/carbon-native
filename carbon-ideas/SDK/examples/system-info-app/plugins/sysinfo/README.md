# sysinfo

The reference plugin for the Carbon SDK. Lives inside the
`system-info-app` example and is built automatically by `carbon dev` /
`carbon build` from the parent app.

It is the *intended* shape of a small, focused, production-quality
Carbon plugin — copy from it when starting a real plugin.

## Surface

| Command           | Kind       | Description                                |
|-------------------|------------|--------------------------------------------|
| `whoami`          | async      | Host facts; optionally enriched with GeoIP |
| `sample_cpu`      | async      | One-shot CPU sample (0..1)                 |
| `watch_processes` | streaming  | `Handle<ProcessWatcher>` returning periodic snapshots |

| Event           | Replay  | Description                              |
|-----------------|---------|------------------------------------------|
| `ready`         | last    | Once after init                          |
| `cpu_sample`    | none    | 1Hz CPU usage fraction                   |

| Handle             | Type tag           |
|--------------------|--------------------|
| `ProcessWatcher`   | `ProcessWatcher`   |

## What it demonstrates

- **Required + optional permissions** with graceful degradation
  (`whoami` works without `net.http`; the field is just `null`).
- **Async commands** running on the plugin's tokio runtime.
- **A streaming command** returning a handle whose Drop tears down
  a runtime task cleanly.
- **A periodic event** emitted from a sampler task spawned in `init`
  and stopped via `CancellationToken` on `on_unload`.
- **Hot-reload state preservation** — the recent sample history
  survives reload via `Persist`, so the UI graph doesn't blink.
- **A devtools panel** using the closed widget set.

## Build

The parent app builds it. To build manually (e.g. from CI):

```sh
cd plugins/sysinfo
cargo build --release
cargo test
```

The artifact is at `target/release/sysinfo.{dll,so,dylib}`. The
Carbon CLI handles the copy into the app bundle on `carbon build`.
