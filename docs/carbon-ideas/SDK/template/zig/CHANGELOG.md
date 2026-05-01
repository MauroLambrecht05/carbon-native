# Changelog

All notable changes to this plugin are documented here. The format is
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this
plugin tracks [Semantic Versioning](https://semver.org/) for its own
public surface (its commands and event payloads). The Carbon ABI it
targets is governed separately — see
[`../../docs/07-versioning.md`](../../docs/07-versioning.md).

## [Unreleased]

### Added

- Initial scaffold from `carbon plugin create --use-zig`.
- Commands: `ping`, `echo`.
- Event: `ready` (replay = "last").
- Hot-reload state preservation via `Snapshot` on the call counter.
- Bench step (`zig build bench`) with dispatch / codec micros.

### Notes

- Targets ABI version 1.
- The `[permissions]` block is intentionally empty; declare what you
  need before adding a command that calls a host capability.
