# Inspector panels (the four v1 panels)

This file describes the v1.0 inspector. What it shows, what data the agent collects, what the front-end looks like, and what we are explicitly not shipping in v1. The wire-protocol question — what shape the bytes on the WebSocket take — is `cdp-shape-question.md`. This file is about *content*: what the developer sees when they open the inspector and start poking at a running carbon-native app.

The premise is that carbon-native owns the entire stack from the JSX file the developer wrote down to the pixels the user sees. That ownership is what makes a custom inspector worth the cost of building. React DevTools can show you the React tree but can't show you the DOM diff or the layout or the paint that the browser does downstream of it. Chrome DevTools can show you the DOM and layout and paint but can't see React's reconciler. SwiftUI's preview tooling is the closest thing to "one tool sees the whole stack," and even there the tooling is more about preview-and-edit than introspection. Carbon-native can show you the entire chain — signal updated → effect ran → scene-graph node mutated → layout invalidated → paint enqueued → frame presented — as a single causal trace, because the kernel sees every step. That is the differentiator. v1.0 needs to demonstrate it well enough that a developer who's spent a day debugging in React DevTools immediately understands the value.

## Why four panels and not three or six

Four panels covers the four kinds of question a developer asks while debugging a UI app: "what does the tree look like right now," "why did this thing re-render," "what is the JS layer talking to," and "why is this slow." Each of those questions needs its own view; they don't compose well into a single panel. Six panels would mean adding "logs" (already covered by stderr in v1, by `tracing-and-profiling.md` in v1.1) and "memory" (covered by Tracy traces, plus we don't yet have a heap-profiling story to surface), which dilutes the v1 message. Three panels would mean dropping one of the four, and each of the four is genuinely load-bearing for someone's day-to-day debugging.

The four panels are: scene-graph inspector, reactivity dependency graph, IPC log, frame timeline.

## Panel 1: scene-graph inspector

The scene graph is the tree of nodes that tiny-skia paints from. Each node has a position, a size, layout constraints, computed style properties, a paint operation, and a parent. The inspector renders this tree on the left, much like Chrome DevTools' Elements panel renders the DOM. Clicking a node selects it; the right side shows its computed properties (layout box, paint properties, accessibility role) and a "go to source" link that opens the JSX expression that produced it.

Crucially, the inspector also supports **picking** — click a region of the running app's window, and the inspector highlights the responsible scene-graph node. This is the Flutter widget inspector's killer feature, and React DevTools' equivalent. Without picking, the inspector is "scroll through a tree of 500 nodes looking for the one you care about." With picking, the developer points at the broken thing and the inspector tells them exactly which component in their code produced it.

Picking requires two-way communication between the inspector and the kernel. The inspector sends `Carbon.SceneGraph.startPicking`; the kernel switches into pick mode (the next mouse event in the window is intercepted, the corresponding scene-graph node id is sent back to the inspector via `Carbon.SceneGraph.picked`, and pick mode exits). The kernel-side instrumentation is a single hook in the input dispatch path.

The data the agent emits per node:

- A stable opaque id (assigned at scene-graph node creation, persists across re-renders if the node identity is preserved).
- The JSX source location that produced the node (file, line, column) — comes from the Babel transform's source maps.
- The layout box (x, y, width, height) post-Taffy.
- The paint properties (background, border, opacity, transform).
- The computed accessibility role and label (if AccessKit is wired in by then; if not, this column is empty in v1.0).
- The parent id and ordered child ids.

The inspector doesn't poll. The kernel pushes a `Carbon.SceneGraph.update` event whenever the tree changes (per commit, per the reactivity scheduler). The inspector applies the structural diff to its local mirror and re-renders.

Coalescing matters. A "set 50 properties on one node" sequence is one update event with 50 property deltas, not 50 update events. Otherwise the WebSocket gets saturated and the inspector lags the running app by hundreds of milliseconds.

## Panel 2: reactivity dependency graph

The reactivity panel is where carbon-native's deepness shows the most. Solid's reactive primitives (`createSignal`, `createMemo`, `createEffect`) form a dependency graph: signals are roots, memos are derived values, effects are leaves that produce side effects (DOM writes in browser Solid; scene-graph writes in carbon Solid). When a signal changes, Solid re-runs every memo and effect that read it, transitively. The reactivity panel visualises this graph.

Each signal, memo, and effect gets an opaque id and reports the following to the agent:

- Owner identity (the component that created it, derived from the Solid `createRoot` or component tree).
- Kind (signal | memo | effect | resource).
- Read dependencies (the ids it read on its last execution).
- Last-dirtied-by (which signal write caused this node to re-run on the most recent commit).
- Last value hash (BLAKE3 of the serialised value, NOT the value itself — values can contain PII, hashes don't).
- Frame number of last execution.

The UI is a force-directed graph, with signals at the periphery and effects in the centre. Clicking a node expands a side panel showing the source location, recent execution history, and the "what made this re-run" trace — a backward walk through the dependency edges to whichever signal write triggered the cascade.

The "what made this re-run" trace is the killer feature. Stale-signal bugs in fine-grained reactive systems are the worst class of bug to debug because the symptom (this thing didn't update when I expected) is far from the cause (the effect that should have re-run wasn't subscribed to the signal that changed, because the subscription was set up inside a conditional). The trace turns "I have no idea why this didn't update" into "the trace shows the effect last ran at frame 1402, the signal wrote at frame 1500, but the effect wasn't subscribed at frame 1500 because the subscription path went through a conditional that was false." That is a 30-minute bug instead of a 3-hour bug.

Values flowing across the wire are hashes by default. The developer can opt-in to include actual values (`Reactivity.observeValues = true`) for sessions where they're sure the data isn't sensitive. PII in devtools traces is a real concern; default-off is the right default.

## Panel 3: IPC log

The IPC log is the single most underrated debugging tool in a desktop framework. Every `nativeFn` call goes through one chokepoint in the kernel — the JS-to-plugin dispatch path. Tee that chokepoint to the agent. Each call records:

- Timestamp.
- Plugin name and command name.
- Arg shape (the structural shape of the args, NOT the values, by default).
- Return shape.
- Latency (call site to return, in microseconds).
- Permission token used (which capability the call drew from).
- Source location of the call site (from the Babel transform's source maps).
- An opaque trace id for correlating with the frame timeline.

The UI is a chronological list with filters: by plugin, by command, by latency (slow calls highlighted), by source location. Click a row to expand; see the arg shape, the return shape, the call stack from the JS side.

This is where carbon-native beats Tauri's debugging story unambiguously. Tauri's `invoke` is stringly typed — `invoke('do_thing', { ... })` resolves to a Rust function via a string lookup, and Tauri's devtools (which are Chrome DevTools in the webview) have no idea what the call meant. Carbon's `nativeFn` is statically known; the build pipeline knows which plugin command it resolves to, what types it takes, and what it returns. The inspector can show that without having to parse JS at runtime.

Argument values are shape-only by default. Opting in (`IPC.observeValues = true`) records the actual values. Same PII argument as the reactivity panel; same default.

The IPC log is also where the dev figures out "is my plugin call slow?" If a `clipboard.read()` takes 12 ms because the plugin is doing a synchronous OS call on the UI thread, the IPC log shows it as a bright-red 12-ms entry. Tracking down "why is my UI janky" usually starts with "is anything in the IPC log over a few milliseconds?"

## Panel 4: frame timeline

The frame timeline is the per-frame view of where time goes. Each frame is a row in a flame chart; within a frame, sub-spans show input dispatch, JS effects, layout, paint, damage compose, present. Spans that overshoot their budget glow red.

This panel reuses the Tracy zones from `02-binary-size-and-cold-start/tracy-instrumentation.md`. The Tracy zones produce data; the frame timeline panel renders it. In v1.0, the panel is a simplified flame chart focused on per-frame work — Tracy's full UI is more powerful, but it's a separate desktop app. Most developers want the inspector-embedded view for quick "is this frame OK" checks; Tracy stays the tool for deep performance investigations.

Per-frame metadata the agent emits:

- Frame number.
- Total wall-clock time.
- Input events processed.
- Reactive updates (which signals fired, which effects ran).
- Layout work (which subtrees re-laid out).
- Paint work (which damage rectangles).
- Present time.

Export is supported: `Carbon.Frame.export(frameNumber)` produces a Chrome `tracing` JSON blob that loads into Perfetto. This is for sharing frame traces in bug reports without requiring the recipient to install Tracy.

The frame timeline doesn't display GPU time in v1.0 — there is no GPU work in the kernel (CPU rasterizer). When the canvas plugin (`carbon-canvas`) is loaded, GPU spans appear; those come from the plugin, not the kernel.

## What's deliberately NOT in v1

The following are explicit v2 features. Do not pretend any of them are coming for v1.0.

**Time-travel debugging.** Step backwards through reactive updates, replay from a chosen frame. The implementation is large (L per the source material), and it requires the scheduler to be centralised in a way it isn't yet. v1's scheduler distributes work; centralising it is part of the framework-layer evolution in `08-framework-layer/`. Time-travel rides on that. Probably v2.

**Scene-graph diff over time.** "What changed between frame N and frame N+1" as a structured diff. Useful, doable, but downstream of compile-time scene flattening (in `16-performance-baselines/` and `08-framework-layer/`). v2.

**Reactive replay of recorded sessions.** A user reports a bug, uploads a `.carbontrace` file, the developer replays it locally. Big feature, big infrastructure (recording format, deterministic replay including `Math.random` and `Date.now` interception, plugin call recording). v2.

**Remote inspection over SSH for shipped builds.** Production app on a customer's machine, debuggable through a signed-token-gated CDP endpoint. Massive security surface (token expiry, scoped capabilities, transport over named pipe rather than TCP). v2.

**GPU memory and frame budget integration.** Useful when wgpu is in play (canvas plugin), out of scope for the CPU-rasterizer kernel. Probably ships as part of `carbon-canvas` plugin's own devtools, not the kernel inspector.

**Custom devtools panels exposed by plugins.** The `devtools.panel` capability — a plugin author registers their own panel that the inspector loads. v2 SDK-side feature.

**Heap snapshots.** Snapshot the JS heap, walk it, find the leak. QuickJS doesn't natively support this; we'd be writing it ourselves. v2 if at all.

**Network panel.** Carbon-native has no first-party network. HTTP is a plugin (`carbon-net`). The plugin can expose its own panel via the v2 plugin-devtools API. v1 has nothing here.

The deferred list is roughly 70% of what a "complete" devtools would offer. That is fine. v1's job is to clear the floor — make the inspector a tool you'd use rather than a thing you tolerate. v2's job is to make it a tool you'd brag about.

## The inspector front-end is dogfooded in carbon

This is a deliberate architectural choice with a strategic payoff. The inspector UI itself is a carbon-native app — Solid + JSX + tiny-skia, exactly the same stack the developer is using to build their own apps. Reasons:

First, **dogfooding pressure is the best test the framework gets.** If the framework is missing a feature the inspector needs (a virtualised scrolling list for the IPC log, a force-directed graph for the reactivity panel, robust text selection for the source view), the inspector team feels it before any external developer does. That pressure produces the bug reports and feature requests that make the framework actually production-ready.

Second, **it's the most visible demo carbon-native gets.** "Here's the carbon-native inspector, written in carbon-native, attached to a carbon-native app" is a stronger marketing message than any landing-page screenshot.

Third, **it forces the framework to handle the awkward cases early.** A devtools app is necessarily a multi-window app (one window for each panel, or a tabbed-window UI), it has to render large lists efficiently, it needs decent text selection and copy-paste, it needs keyboard navigation (arrow keys in the tree view), it needs to handle a long-running WebSocket connection without leaking effects. All of these are features regular carbon-native apps will need eventually; building the inspector forces us to build them.

The cost is that the inspector can only ship after the framework has the features the inspector needs. A multi-window setup has to work. A virtualised list has to work. AccessKit integration has to be at least basic (the inspector itself should be accessible). v1.0 inspector and v1.0 framework feature set become coupled.

Mitigation: the inspector ships at v1.0 with a minimal feature set if some framework features aren't ready yet. A simple flat list instead of a force-directed graph. A non-virtualised IPC log that struggles past 10,000 entries. The polished version comes in v1.1 once the framework can handle it.

## How the agent is wired in

The agent — the in-process collector that emits events to the WebSocket — lives in two places.

In the kernel, it's a Rust module behind a `debug_inspector` feature flag. When the flag is off (release builds by default), every agent call site is a no-op compiled out. When the flag is on (dev builds), the agent is initialised, opens a WebSocket on `localhost:9229` (default; configurable via `--inspect-port`), and waits for a client to connect. There is exactly one WebSocket connection at a time; if a second client tries to connect, the first is disconnected with a "client replaced" frame.

In the framework (Solid + carbon-specific glue), the agent is a TS module that exposes hooks the framework calls when reactivity events happen. The TS agent talks to the kernel agent via the JS-to-Rust bridge — same path that plugin calls use, because reusing infrastructure is cheap.

The agent uses bounded ring buffers everywhere. A burst of 10,000 reactive updates per frame would saturate any reasonable WebSocket; the buffer drops the oldest events and surfaces a "buffer overrun" event so the developer knows they missed data. v1.0 default buffer: 10,000 events, ~5 MB peak. Configurable.

The agent never blocks the running app. If the WebSocket is slow, the buffer drops events; the kernel keeps running.

## Effort

Per the triage synthesis, the inspector is roughly 8 weeks of work to ship the four panels, the agent, the wire protocol implementation, and a dogfooded front-end. That's an L-sized commitment.

Realistic phasing:

- Week 1-2: agent + WebSocket server + CDP-shape skeleton (per `cdp-shape-question.md`). Scene-graph picker working end-to-end. One panel barely working.
- Week 3-4: scene-graph panel polished + reactivity panel agent + reactivity panel skeleton.
- Week 5-6: IPC log + frame timeline. Tracy zones already exist (`02-binary-size-and-cold-start/tracy-instrumentation.md`); we're surfacing them.
- Week 7-8: dogfood front-end polish, multi-window setup, virtualised lists, source-link integration, end-to-end testing on Windows + macOS + Linux.

This is aggressive. Realistic-realistic might be 10-12 weeks. The schedule has to be coupled to the framework feature work because the front-end is itself a carbon app.

## Open sub-questions

1. **Does the inspector front-end ship as a separate downloadable app or bundled into the CLI?** Separate app means a separate download (or `carbon inspect` spawns the CLI bundling logic to find the inspector binary on disk). Bundled means `carbon inspect` Just Works but the inspector binary lives inside the CLI. Probably separate, in line with the `carbon-canvas` plugin pattern, but the call hasn't been made.
2. **Is the inspector's own scene graph visible in itself?** The inspector is a carbon app; if you `carbon inspect` the inspector itself, do you see the inspector's tree? Yes, but it's recursive — opening a fourth instance of inspect-the-inspector would be amusing but probably useless. Default: refuse to inspect a process that's already running an inspector agent.
3. **What's the picker behaviour when the inspector is on a different monitor than the inspected app?** Cross-monitor picking works (the OS gives us global cursor coordinates) but the UX has to handle "click in the inspector window, see the picked element on the other monitor." Probably fine; needs testing.
4. **How does the IPC log handle plugins that emit signals (event streams) rather than command/response?** A plugin event isn't a single call/return; it's a long-lived subscription. The IPC log shows the subscription event and each delivered event. Subscription lifecycle (subscribe / unsubscribe) is recorded.
5. **Does the inspector survive kernel restarts in dev?** When the user saves a file and the bundle reloads, the kernel state is partially reset. The WebSocket connection is held by the dev-loop process and the inspector reattaches; the inspector's local mirrors are reset along with the kernel. UX has to handle "you might briefly see stale data after a reload."
6. **Logs panel: included in v1 or v1.1?** Console.log output and `tracing` events together would form a fifth panel. v1.0 punts to stderr; v1.1 might add a logs panel that consumes from the same wire.

These can wait. The four-panel commitment above is the v1.0 deliverable.
