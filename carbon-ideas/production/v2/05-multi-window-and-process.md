# Multi-Window and Multi-Process Maturity

v1 has windows. v2 makes windows a first-class architectural primitive.

## 5.1 Shared engine with worker windows

**Goal.** A second window opens in <50 ms and shares the JS heap and plugin set with the first.

**What ships.**
- The engine runs one OS process per app by default; each window is a `wgpu`/Skia surface with its own render thread, sharing the JS isolate and the plugin clients.
- Heavy windows (e.g. a video editor's preview) opt into `kind: "isolated"` and get their own renderer process, communicating via the engine's existing IPC bus.
- Window identity is a stable string; reactive subscriptions can be window-scoped (`signal.scoped(windowId, ...)`).

**Why now.** v1 assumed one window per app implicitly. v2's stdlib (drag-and-drop framework, side-panels) requires real multi-window.

**Risks.** Shared isolate means a JS error in window A can block window B. Mitigation: per-window microtask queue + watchdog; runaway tasks get a 200 ms budget before the window is restarted.

**Effort.** L.

## 5.2 First-class window choreography

**Goal.** "Open a modal", "present a sheet", "show a side-panel" are one-line calls, not five-step DOM dances.

**What ships.**

A `windows` API on the global runtime:

```ts
const settings = await windows.modal("settings", { parent: main, size: [600, 400] });
const inspector = await windows.sidePanel("inspector", { side: "right", width: 320 });
const wizard = await windows.present("wizard", { transition: "slide-up" });
```

Each shape has platform-correct defaults: modals are sheets on macOS, dialogs on Windows; side-panels are docked subwindows; "present" is a full-window swap with backstack.

Backstack: `windows.back()`, `windows.canGoBack()`. Inspired by mobile but useful on desktop wizards.

**Why now.** Stdlib v2 (item 7) consumes these primitives; without them every author rolls their own.

**Risks.** Platform divergence in transition timing. Mitigation: animations are spec'd by curve+duration, not by host OS animation API.

**Effort.** M.

## 5.3 Cross-window state sync

**Goal.** A signal in window A is observable in window B without manual IPC.

**What ships.**
- `signal.shared(name, init)` — a signal addressable across all windows of the same app. Engine maintains the source of truth; per-window subscriptions debounce.
- Conflict policy: last-writer-wins by default; CRDT (LWW-Map, OR-Set) opt-in via `kind: "crdt"`.
- The DSL recognises `native signal shared.<name>` as syntactic sugar.

**Why now.** Stdlib's drag-and-drop framework, multi-window editors, and the inspector all need this. Implementing it once in the engine is cheaper than every app reinventing it.

**Risks.** Shared signals encourage coupling; tempting to put "everything" in shared state. Mitigation: dev mode warns when a shared signal has >10 subscribers across a build, suggesting per-window scoping.

**Effort.** M.

## 5.4 Window state persistence

**Goal.** Closing and reopening the app restores window positions, sizes, and (opt-in) per-window state.

**What ships.**
- The engine persists window geometry per `(app, window-id, display-set-fingerprint)` to a small SQLite DB in the OS state dir.
- Display-set fingerprint = sorted tuple of monitor identifiers; restoring on a different fingerprint falls back to OS-default placement.
- App-level opt-in: `windows.persist({ geometry: true, state: ["selectedTab", "scrollPos"] })` — listed signals are serialised on close, restored on open.
- Default policy: geometry yes, state no (apps opt in case-by-case).

**Why now.** Tauri-class apps roll this themselves and get it subtly wrong. v2 ships the right answer.

**Risks.** State serialization across schema changes. Mitigation: persisted state has a schema version; mismatch silently drops to defaults.

**Effort.** M.

## 5.5 Process model summary

| Concern | Default | Opt-in |
|---|---|---|
| Engine process | One per app | `--standalone` produces one per binary |
| Renderer thread | One per window | One per surface (multi-surface windows) |
| JS isolate | Shared across windows | Per-window via `kind: "isolated"` |
| Plugin process | One per plugin (v1 model) | In-process via `trust = "high"` (rare) |
| Worker pool | Engine-global | Per-window via `worker fn` scope override |
