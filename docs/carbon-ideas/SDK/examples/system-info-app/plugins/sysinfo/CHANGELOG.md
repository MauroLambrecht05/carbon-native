# Changelog

## [Unreleased]

### Added

- Initial reference implementation.
- Commands: `whoami`, `sample_cpu`, `watch_processes`.
- Events: `ready` (replay = last), `cpu_sample` (drop policy).
- Handle: `ProcessWatcher` with cancellation + backpressure metrics.
- Devtools panel: `sysinfo.processes`.
- `Persist` on State to preserve CPU sample history across reload.
