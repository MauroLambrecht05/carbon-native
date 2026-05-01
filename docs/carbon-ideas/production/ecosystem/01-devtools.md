# Devtools & Inspector

## Why this is Tier 0

Tauri inherits Chrome DevTools for free because the UI is HTML inside a webview. Carbon inherits nothing — its UI is Skia draw calls against a scene graph in a Rust process. Without a custom devtools surface, a developer hitting a frame stutter or a stale signal has *no recourse beyond `println!`*. Flutter learned this expensively (the original Observatory, then DevTools v2); Carbon should learn it cheaply by shipping devtools alongside v1.

Because Carbon owns both ends of the wire (framework scheduler + engine renderer), the inspector can be *deeper* than React DevTools: it can show signal → effect → scene-graph mutation → GPU op as a single causal chain. Nothing in the web ecosystem does this; SwiftUI's preview tooling is the closest analog.

## Pillar location

New top-level folder: `devtools/`.

```
devtools/
├─ protocol/      # wire format (CDP-style JSON-RPC over websocket)
├─ agent/         # in-process collector compiled into framework + engine
├─ ui/            # the inspector app itself, written in Carbon (dogfood)
└─ cli/           # `carbon inspect`, headless export, CI snapshots
```

The agent ships as part of `framework/core` and the engine, behind a debug feature flag (zero cost in release). The UI is a separate Carbon app — this is the single best dogfooding opportunity Carbon has, and it forces the framework to handle "an app that introspects another app" early.

## Sub-systems

**Reactivity inspector.** Equivalent of React DevTools' Profiler. Each `signal`, `derive`, `effect` gets an opaque ID and reports `{owner, kind, dependsOn[], dirtiedBy, lastValueHash, frameNo}` to the agent. The UI shows a force-directed graph plus a "what made *this* effect re-run" backtrace. The hash, not the value, leaves the process by default — values are opt-in to keep PII out of devtools traces.

**Scene-graph inspector.** Tree view of Skia scene nodes, with picking: click a region of the running app, get the responsible node, its component owner, its layout constraints, and the `draw {}` block (if any) that produced it. Flutter's widget inspector but augmented with the GPU op list — selecting a node shows the actual `SkPicture` ops it produced.

**IPC / plugin-call inspector.** Every `native fn` call goes through one chokepoint. Tee that chokepoint to the agent: timestamp, plugin, command, arg shape (not values unless opted in), return shape, latency, permission token. This is where Carbon beats Tauri — Tauri's `invoke` is opaque because it's stringly typed; Carbon's is statically known.

**Frame profiler.** The framework already runs a per-frame scheduler. Instrument it: each frame emits a span tree (`commit → layout → paint → flush`) with sub-spans for effects and draw blocks. Render as a flame graph; export to Chrome `tracing` format so Perfetto Just Works.

## Wire protocol

Steal CDP's shape (JSON-RPC over websocket, domains, events) but not its content. CDP-shape means existing tooling like `wscat`, `chrome://inspect`, and Perfetto importers Just Work for the parts that overlap. Domains: `Runtime`, `Reactivity`, `SceneGraph`, `IPC`, `Frame`. Versioned with semver; agent and UI negotiate on connect.

## v1 vs later

**v1:** scene-graph tree + picking, reactivity dependency graph (no time travel), IPC log, frame timeline. Connect via `carbon dev --inspect`, ws on `localhost:9223`.

**Later:** time-travel debugger (record/replay signal updates), heap snapshots of the scene graph, GPU memory tracker, plugin sandbox audit view, remote inspection over SSH for shipped builds.

## Risks & dependencies

- Performance overhead in dev — feature-flag at the Rust/framework level, not runtime-toggled.
- Protocol churn — version aggressively; reject mismatched agents loudly.
- Dogfooding circular dep — agent must have a "self-host" mode that talks to a separate process, never its own pid.
- Depends on: stable framework reactivity API (testing reuses the same IDs), language tooling source maps DSL → TSX → component (doc 03).
