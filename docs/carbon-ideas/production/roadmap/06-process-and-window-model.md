# 06 — Process and Window Model

## A. One engine per window vs shared engine

**Problem.** A Carbon app may show one window or twenty. Each window
needs a Skia surface, a JS realm to run components, and possibly its
own scheduler. Running them all in one process saves memory and IPC;
running them in separate processes survives crashes and isolates
permissions.

**Prior art.**
- *Electron* — one renderer process per window by default; "main"
  process for chrome/IPC. BrowserWindow is heavy.
- *Tauri* — single Rust process; webviews share it. Lighter.
- *Chrome* — site-isolated processes; cross-origin iframes also get
  their own.
- *macOS apps* — typically one process; windows are NSWindows in the
  same address space.

**Options.**
1. *One process, one engine, multiple windows.* One Skia GL context per
   window (or shared context with surfaces); one JS realm per window;
   one scheduler arbitrating between them. Lightest.
2. *One process, one engine per window.* Same process, but each window
   gets its own scheduler, JS realm, scene graph. More memory; better
   isolation in scheduling.
3. *One process per window.* Electron-style. Strongest crash isolation;
   highest cost.

**Recommendation.** Option 2 as the default. The scheduler discussion
in 01 already presumes per-window scheduling; making each window a near-
sandbox simplifies the security story and matches user mental models
(one window crashing should not take the others). Option 3 is reserved
for windows hosting third-party plugins where the threat model warrants
it.

**Open questions.**
- One JS realm per window or one shared realm with multiple roots? V8
  isolates are not free to spin up; sharing means a slow plugin in one
  window can stall another.
- GPU context sharing — Skia + ANGLE/Metal can share GL contexts but
  the bookkeeping is real.

**Effort.** M for option 2; multi-quarter for option 3 if wanted.

## B. OS process model

**Problem.** Carbon needs to coexist with OS expectations: app icon in
dock, single-instance behavior on Windows, app-namespace on macOS, MIME
handlers, deep links.

**Prior art.**
- *Tauri* — sets up app metadata via `tauri.conf.json`; spawns a single
  process; single-instance plugin available.
- *Electron* — `app.requestSingleInstanceLock()` and friends.
- *Wails* — minimal; mostly relies on the OS.

**Options.**
1. *Conventional desktop app.* Single process by default;
   single-instance opt-in. Nothing fancy.
2. *Background service + UI process.* Useful for things like Discord
   that have a persistent backend; overkill for most apps.
3. *Daemon mode for plugin hosts.* Plugins run in a sibling process; UI
   process talks to them via IPC. Crash isolation; complexity.

**Recommendation.** Option 1 baseline; option 3 selectable per-plugin
via manifest field (`plugin.toml`'s `host = "in-process" | "isolated"`).
Default to in-process; let security-sensitive plugins opt out.

**Effort.** Baseline S. Isolated host M.

## C. IPC topology

**Problem.** With multiple windows, possibly multiple processes, and
plugins that may or may not be isolated, message routing has to be
explicit.

**Prior art.**
- *Electron* — `ipcMain` + `ipcRenderer` + `BrowserWindow.webContents
  .send`; topology is a star with main at the center.
- *Tauri* — `tauri::Manager::emit_to(window, event, payload)`.
- *Erlang* — process IDs; messages are first-class. Closest to a
  "right" answer for actor systems.

**Options.**
1. *Star topology.* All messages route through a single broker (the
   engine). Predictable; broker is the bottleneck.
2. *Direct channels.* Windows can address each other directly; plugins
   too. Faster; harder to monitor.
3. *Bus + addressing.* Single bus, but addresses are first-class
   (`window://main`, `plugin://fs`). Combines the discoverability of 1
   with the efficiency of 2.

**Recommendation.** Option 3. The address-as-string model integrates
with `@needs` (capabilities are also string-keyed) and gives one
mental model for both intra-process (cheap fast path) and cross-process
(serialized) routing.

**Open questions.**
- Are messages typed by the same `plugin.toml` machinery as `native
  fn` calls? Almost certainly yes — same code-gen pipeline.
- Backpressure across the bus: drop, queue, block? Per-channel policy.

**Effort.** Option 3 is M.
