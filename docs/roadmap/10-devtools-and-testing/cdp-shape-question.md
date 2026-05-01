# Choice: do we commit to a CDP-shaped wire protocol now?

This is the load-bearing decision in the devtools-and-testing epic. Every other devtools file gets simpler if you commit to a Chrome DevTools Protocol (CDP) shape; every file gets more complex if you don't. It also has long-term consequences that are hard to reverse — once the inspector ships and external tooling depends on the protocol, changing its shape is a breaking change for everyone who built anything against it.

The decision is not pre-made. This file lays out what each option buys, what each costs, what comparable projects have done, and the question for you to decide. Tell me your call and I'll wire the consequences across `inspector-panels.md`, `tracing-and-profiling.md`, and into the v2 roadmap.

## What "CDP shape" actually means

CDP — the Chrome DevTools Protocol — is the wire protocol that Chrome DevTools uses to talk to a Chromium-based browser. It is the protocol VS Code's JavaScript debugger speaks. It is the protocol Playwright's tracer speaks. It is the protocol the `chrome://inspect` page speaks. It is the protocol Edge DevTools speaks. It is, in practice, the JSON-RPC-over-WebSocket lingua franca of every piece of debugging tooling in the JavaScript ecosystem that wants to attach to "something runtime-shaped."

The protocol has three load-bearing properties. First, it's **JSON-RPC over WebSocket** — a trivially-debuggable wire format that any tool can speak with `wscat` and a text editor. Second, it's organised into **domains** — `Runtime` (eval, exception reporting), `Debugger` (breakpoints, stepping), `Profiler` (CPU profiles), `Console` (log capture), `DOM` (DOM tree, but not relevant to us), `Network` (HTTP traffic), `Performance` (frame timing), and so on. Each domain has methods (request/response) and events (server push). Third, it's **versioned and self-describing** — clients can probe what methods the server supports, and the server announces protocol version on connect.

"CDP shape" doesn't mean we implement the entire CDP. CDP is enormous — Chromium implements thousands of methods across dozens of domains. We implement the subset that genuinely overlaps with what we do (`Runtime`, parts of `Debugger`, `Console`, `Profiler`), and we put our carbon-specific work under a `Carbon.*` namespace (`Carbon.SceneGraph.*`, `Carbon.Reactivity.*`, `Carbon.IPC.*`, `Carbon.Frame.*`). Clients that speak CDP get our standard-domain methods for free; clients that want our deep stuff use the `Carbon.*` extensions.

The key insight is: **we adopt the CDP envelope without committing to any of CDP's content.** The shape of the bytes on the wire (JSON-RPC, domain.method, params, event subscriptions) matches CDP. What we put inside that shape is whatever we want. The cost of adopting the envelope is small — a few hundred lines of agent code to handle the JSON-RPC framing, domain dispatch, event subscription, version negotiation. The benefit is that everything in the JS ecosystem that knows how to talk to a CDP server can probe ours.

## What "invent our own protocol" means

Pick a different shape. Maybe MessagePack-RPC. Maybe a custom binary protocol designed for our specific event shapes. Maybe a gRPC interface. The content is the same (scene-graph data, reactivity data, IPC log data, frame timeline data); the wire is whatever fits our specific needs best.

The argument for inventing our own: the standard-domain parts of CDP are shaped for a browser. `Runtime.evaluate` returns a `RemoteObject`, which is a Chromium-specific shape that includes things like `objectId` (a handle for `Runtime.callFunctionOn`) and `description` (a human-readable summary). We could expose a cleaner shape that fits QuickJS's model better. CDP's `DOM.getDocument` is irrelevant to us. CDP's `Network` domain assumes HTTP semantics that are inappropriate for our IPC. The argument is: CDP is a browser-shaped protocol; carbon-native isn't a browser; let's not contort.

The argument against: every benefit of CDP-shape is exactly the thing we'd lose. No tool integrations come for free. The Chrome DevTools front-end never attaches. VS Code's JS debugger never attaches. Playwright's tracer never attaches. We have to build every adapter ourselves, forever, and most of them won't get built because the cost of building them outweighs the benefit per tool. The "we can do better than CDP for our specific needs" argument is the same argument that has produced fragmented protocols in every domain that touches it (LSP took 5+ years to fully displace per-editor protocols; the W3C has whole rooms full of failed attempts to displace CDP for browsers).

## Option A: commit to CDP shape now (v1.0 ships with CDP envelope, Carbon-specific content)

The proposal. v1.0 ships an inspector wire protocol that is:

- JSON-RPC over WebSocket on `localhost:9229` (the Node.js convention; CDP also uses 9229 by default).
- Standard CDP domains where they overlap meaningfully: `Runtime` (eval JS in the running QuickJS context, capture exceptions), `Console` (capture `console.log` output), `Profiler` (CPU profiles in CDP's standard format).
- `Debugger` domain partially: source list, breakpoint placement at the JS source level, step-in/step-over/step-out. Full debugging is L-effort; v1.0 might ship without breakpoints, but the domain shape is reserved for v1.1.
- Carbon-specific content under `Carbon.*`: `Carbon.SceneGraph.*`, `Carbon.Reactivity.*`, `Carbon.IPC.*`, `Carbon.Frame.*`. These are NOT standard CDP; they're our extensions.
- Version negotiation on connect: client sends `Carbon.Hello { protocolVersion }`, server replies with the version it supports.

**What it buys:**
- **Strategic optionality at zero v1 cost.** In v2, when we want to ship a "Chrome DevTools attaches to a carbon-native app" feature (the v2 roadmap's `06-devtools-v2.md§6.4`), the wire is already right. We don't have to migrate. We don't have to break our v1 protocol. We add CDP method coverage to fill the gaps Chrome DevTools needs (most of `Debugger`, parts of `DOM` we'd map to scene graph), and the rest works.
- **VS Code's JS debugger attaches** to `carbon dev --inspect`. Set a breakpoint in your TSX file, hit it, step through. Works because the runtime is QuickJS and CDP's `Debugger` domain is what JS debuggers speak. This alone is a massive DX win at modest implementation cost.
- **Playwright-style tracing** for E2E. Playwright understands CDP traces; it can analyse a trace from a carbon app the same way it analyses a trace from a Chromium app. The E2E story in `vitest-integration.md` becomes "we use Playwright's trace format; tools that understand it understand ours."
- **Standardised JSON output** for CI integration. CDP traces export to Chrome `tracing` format, which Perfetto reads, which the rest of the perf-engineering world reads. Frame traces are shareable bug reports without bespoke tooling.
- **Familiarity.** Anyone who's debugged a Node.js or Chrome app knows CDP. The mental model transfers.
- **Existing client libraries.** `chrome-remote-interface`, `playwright-core`, `puppeteer`, `devtools-frontend` — Node and Python libraries for talking to CDP servers. Anyone who wants to script against the inspector starts with `npm install chrome-remote-interface`, not "wait, I have to build a client."

**What it costs:**
- **Some standard-domain methods feel awkward.** `Runtime.evaluate` returning a `RemoteObject` with `objectId` semantics is heavier than we'd otherwise need; QuickJS doesn't have a native concept of long-lived JS object handles in the way V8 does. We'd implement a lightweight version (handles that work for the duration of the inspector session, weakly held).
- **Implementation surface is larger than minimum.** The minimum implementation of "show me the scene graph" is one method and one event. Adopting CDP shape means we also implement at least skeletal versions of `Runtime`, `Console`, `Profiler`. About 1.5–2× the code of the "minimum viable" alternative.
- **Discipline cost: we have to track CDP changes.** Chromium evolves CDP. We pin a version and track upstream. Probably 1-2 days per year of "the CDP version we declared support for got updated; check whether anything we use changed shape."
- **Some carbon-specific events don't fit the domain model.** Reactivity events specifically are nothing like anything in CDP. We put them under `Carbon.Reactivity` and the namespace handles it; no contortion required, just a small mental model shift ("our extensions live in Carbon.\*").

**Comparable projects:**
- **Node.js**: ships CDP-shape native via `--inspect`. VS Code's JS debugger talks to Node via CDP. This is the precedent for "non-browser JS runtime exposes CDP."
- **Deno**: ships CDP-shape via `deno run --inspect`. Same shape as Node. Same precedent.
- **Bun**: ships CDP-shape via `bun --inspect`. Same shape. Following the precedent set by Node.
- **Hermes** (React Native's JS engine): partial CDP support. Used for React Native debugging.
- **Tauri**: doesn't need its own inspector protocol because the webview gives them CDP for free. Their JS-to-Rust IPC isn't CDP-shaped, but their UI is; the comparison is asymmetric.
- **Flutter**: invented their own (DDS — Dart Development Service), which is roughly CDP-shaped but Dart-specific. Has had ongoing pain integrating with Chrome DevTools.
- **Electron**: CDP through and through, because it's literally Chromium.

The pattern is clear. Every JS-runtime-shaped project that succeeded ended up shipping CDP. The ones that didn't (Flutter / DDS) have spent years partially undoing the decision.

**Effort:** medium. Per the triage synthesis, "ship a CDP-shape wire" is included in the 8-week DEV-1 estimate. The marginal cost over "ship some custom protocol" is about 1-2 weeks for the CDP-skeleton work.

## Option B: invent our own protocol shape

The alternative. We design a wire protocol optimised for what we specifically do.

**What it buys:**
- **Cleanest fit for carbon-specific content.** No `RemoteObject` weirdness; no awkward mapping of carbon's IPC log into CDP's `Network` domain (we wouldn't try); no concession to a Chromium-shaped data model.
- **Smaller minimum implementation.** A custom protocol can be exactly the methods we need on day one. Maybe 30-50% less initial code.
- **Architectural freedom.** If we want to use MessagePack instead of JSON for size or speed, fine. If we want a binary frame-timeline format that's faster than JSON, fine. CDP's JSON-RPC choice was made in 2008 and hasn't changed; we could pick something newer.

**What it costs:**
- **Every tool integration is a one-off.** VS Code JS debugger? We'd build a CDP↔Carbon adapter, or we'd ship our own debugger in our extension. Playwright? Adapter. Chrome DevTools front-end? Adapter, big effort. Each of these is the kind of thing that gets started, shipped half-broken, and never fully finished. The triage synthesis specifically calls out "Custom protocol → custom tooling → ecosystem dies" as the failure mode.
- **No strategic optionality for v2.** "In v2 we'll ship Chrome DevTools attach" isn't on the table without a protocol migration. Either we never get it or we breaking-change the v1 protocol to add it.
- **External plugin-author tooling has nothing to grab.** A plugin author writing devtools tooling for their plugin (custom panels, custom traces) has to learn our protocol. With CDP shape, they'd be using something they already know.
- **Discoverability is bad.** A developer wondering "can I script the inspector?" goes from "yes, here's the `chrome-remote-interface` you already know" to "yes, but you'll have to learn our protocol from our docs."

**Comparable projects (going custom):**
- **Flutter / DDS** (Dart Development Service). Custom protocol. Has had recurring integration pain.
- **Erlang's runtime tracing** (dbg, recon). Erlang-specific, Erlang-only. Excellent if you live in Erlang; invisible if you don't.
- **CRIU** (Linux checkpoint/restore). Custom protocol; works for its niche; doesn't generalise.

In practice, every successful "tool ecosystem" in this domain has either adopted CDP or paid the cost of being islanded. The Erlang model works for Erlang because Erlang's community is self-sufficient; carbon-native's pitch is that JS developers can use it, and JS developers expect their JS tooling to attach.

**Effort:** unclear. The minimum-viable custom protocol is smaller than minimum-viable-CDP-skeleton. But every adapter we'd build to integrate with existing tools costs more than the CDP-skeleton would have. Probably break-even at 12 months; clearly worse at 24+.

## Option C: ship custom now, migrate to CDP in v2

The "best of both worlds" option, except both worlds turn out to be worse.

**What it buys:**
- **v1 ships sooner** (a few weeks). The custom protocol is faster to design and implement.
- **No risk of getting CDP wrong** at v1. We learn what we actually need, then build the CDP shape against that.

**What it costs:**
- **v1.0 to v2 is a breaking change.** Every script and tool built against v1 stops working. We become a project where "the inspector protocol changed, sorry" is part of the major-version migration story. Trust hit.
- **The migration is the hardest part, deferred.** Designing CDP-shape from scratch is moderate effort; designing CDP-shape AND migrating from a custom protocol AND keeping users happy through the migration is significantly harder. The "we'll do it later" rarely becomes "we did it well later."
- **No v1 strategic optionality.** External tools never attach to v1.0 inspector. So v1.0's inspector ecosystem is "us and only us" by construction.

The only scenario where Option C makes sense is "we'll never actually do v2's CDP migration, so let's call this Option B with a face-saving promise." If we're going to ship CDP shape *eventually*, we may as well ship it at v1 — the marginal cost is small and we keep all the optionality.

**Effort:** small short-term, large long-term, often Option B in disguise.

## What the triage synthesis recommends

The triage synthesis (`_archive/00-triage-synthesis.md`, DEV-1) calls CDP-shape "**Critical**: commit to CDP shape now even if Carbon-specific domains only — opens the door for Chrome DevTools attach in v2 at zero cost later." This is a P0 commitment in the synthesis.

The source material (`carbon-ideas/production/ecosystem/01-devtools.md`) is even more direct: "Steal CDP's shape (JSON-RPC over websocket, domains, events) but not its content." The argument is identical to the one above — wire shape gives us tool integrations; content stays ours.

`carbon-ideas/production/v2/10-standards-and-interop.md§10.4` makes "Custom protocol → custom tooling → ecosystem dies" explicit and recommends CDP for v2. v1 committing to CDP shape means v2's commitment is automatic.

The synthesis effectively pre-recommends Option A. This document does not pre-decide; the recommendation is here for context.

## What "CDP shape but not CDP content" looks like in practice

If you pick Option A, here's what v1 ships, concretely:

- WebSocket server on `localhost:9229` (override with `--inspect-port`).
- JSON-RPC framing (id, method, params, result/error, optionally `sessionId`).
- Standard domains, partial: `Runtime` (`enable`, `evaluate`, `consoleAPICalled`, `exceptionThrown`), `Console` (`enable`, `messageAdded`), `Profiler` (`enable`, `start`, `stop`, `Profile` event with V8-CPU-profile-shape data — QuickJS doesn't have native support but we generate the equivalent shape from Tracy zones).
- `Debugger` domain: `scriptParsed`, `scriptSource`, `pause`, `resume`, `stepInto`, `stepOver`, `stepOut`, `setBreakpointByUrl`. v1.0 may ship without breakpoints; the domain shape is reserved.
- `Carbon.*` extension domains: `Carbon.SceneGraph` (`getDocument`, `getNode`, `startPicking`, `picked`, `update`), `Carbon.Reactivity` (`enable`, `getGraph`, `dirtied`, `executed`), `Carbon.IPC` (`enable`, `callStarted`, `callCompleted`, `callFailed`), `Carbon.Frame` (`enable`, `frameStarted`, `frameCompleted`, `export`).
- A `Carbon.getSupportedMethods` introspection method that lists what we've actually implemented, so clients can probe rather than guess.
- Version negotiation: `Carbon.Hello { protocolVersion: "carbon/1.0" }` on connect; server replies with `{ protocolVersion: "carbon/1.0", cdpEquivalent: "1.3" }` indicating which CDP version's standard-domain shapes we follow.

The scope above is what fits in 8-10 weeks of work, including the inspector front-end. We are NOT shipping the full CDP — that would be a multi-year effort. We're shipping a CDP-shaped envelope with our content inside.

## What revisiting this looks like

Two checkpoints:

**At v1.0 ship**: did the "external tools attach for free" claim materialise? Try it. Point VS Code's JS debugger at a `carbon dev --inspect` session and see if breakpoints work. Try the Chrome DevTools front-end (`chrome://inspect` → discover targets at `localhost:9229`). If the answer is "yes, mostly, with a few rough edges," the bet is paying off. If the answer is "no, every tool requires its own adapter anyway," we picked the wrong cost/benefit ratio.

**At v2 planning**: is "Chrome DevTools attaches to a carbon-native app" feasible without breaking changes to the v1 protocol? If yes, the strategic optionality cashed out. If no — if we have to extend in incompatible ways — the bet partially failed.

If both checkpoints come back negative, we wrote some excess CDP-skeleton code we didn't need. That's a small cost, recoverable.

## The question for you

**Do you want the v1.0 inspector protocol to be CDP-shaped (with our content under `Carbon.*` extensions) — paying a moderate upfront cost for strategic optionality and tool integrations — or do you want a custom protocol optimised for our specific needs?**

If you pick **Option A (CDP shape)**: I write the consequences into `inspector-panels.md` (the agent's wire format becomes CDP-shape JSON-RPC, with the four panels' content under `Carbon.*`), into `tracing-and-profiling.md` (frame data exports to CDP/Perfetto format), and into the v2 roadmap's `production/v2/10-standards-and-interop.md` (which currently assumes v1 already adopted CDP shape; it does, retroactively, once you commit).

If you pick **Option B (custom protocol)**: I write the consequences differently — the inspector becomes a self-contained ecosystem, the v2 "Chrome DevTools attaches" feature becomes a multi-quarter migration, and we get to design our protocol as we please. I'd flag in the docs that this is the path we chose deliberately.

If you pick **Option C (custom now, CDP later)**: I'd push back on this. It is almost always Option B in disguise. If you want Option C, tell me and I'll write it up, but I'd want to flag it explicitly as "we accept a v1→v2 breaking protocol migration as part of this choice."

The recommendation in source material is Option A. The recommendation here is "you decide and tell me." The question is yours.

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. **What CDP version do we declare compatibility with?** CDP 1.3 is the current published spec (as of when this was written). Pin it; track changes per major release.
2. **Do we ship a launch.json snippet for VS Code in the docs?** If we go Option A, yes — "here's how to attach VS Code's debugger to your carbon app" is a concrete win that should be documented day one.
3. **What's the policy for adding new methods/events?** Additive is fine within a minor version; renames/removes are major-version changes. Same shape as the plugin ABI policy in `03-plugin-system/versioning-policy.md`.
4. **Authentication on the WebSocket?** v1: localhost-only, no auth. v2: signed-token auth for remote inspection.
5. **Does the agent support multiple concurrent connections?** v1: one client at a time, second client kicks the first. v2: multiple read-only clients + one writer.

These can wait until you've picked the protocol shape.
