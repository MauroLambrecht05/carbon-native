# Choice: in-process forever, or commit to a tiered sandbox model?

Per `_archive/00-triage-synthesis.md§1`, this is the single most important architectural decision in the plugin epic. Every other plugin choice — ABI shape, hot reload mechanics, performance budget, security story, language tiers — depends on whether plugins live forever in the host's address space or whether the framework promises a future tiered model with subprocess and possibly WASM isolation.

It's also the decision that, if gotten wrong in either direction, has the biggest cost. Pick "in-process forever" and we paint ourselves into a Pulse-Audio-shaped corner: every plugin bug crashes the host, every untrusted-plugin proposal hits a wall, and the v2-tier-up story is a major-version ABI break. Pick "tiered from v1" and we plumb a process boundary we never need, accept years of latency overhead for a hypothetical threat we don't yet face, and over-engineer at the cost of shipping.

This document lays out three options, what each one buys, what each one costs, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences across abi-design.md (the v-table shape's handle discipline depends on tier ambitions), permission-model.md (subprocess tiers can do OS-level enforcement that in-process can't), distribution-format.md (the manifest may need an `isolation = "..."` field), and the cross-reference into `04-security-and-capabilities/` where the threat-model questions live.

## What the three actual shapes look like

There are three classes of plugin isolation that show up in the source material, with concrete latency and binary-cost implications.

**In-process** (dlopen + v-table dispatch): the plugin's `.dll`/`.so`/`.dylib` is loaded into the host's address space. Function calls are direct C-ABI dispatches — typically 50–100 ns per call, dominated by argument marshalling and the v-table indirection. The plugin shares the host's heap, the host's threads, the host's process credentials. A buffer overflow or panic in the plugin can corrupt or crash the host.

**Subprocess** (forked child + shared-memory ring): the plugin runs in its own OS process. Communication is via SPSC ring buffers in shared memory plus an eventfd / Mach port / NamedEvent for wakeups. Per `carbon-ideas/features/performance/06-ipc-and-plugin-boundary.md`, the latency budget is roughly 5 µs per call — the wakeup syscall plus the ring-buffer round-trip, plus serialization of the call. Crash isolation is full; a plugin panic exits the child without affecting the host.

**WASM** (wasmtime instance): the plugin is compiled to WebAssembly and runs in a host-embedded `wasmtime` runtime. Capability access is mediated by the host imports the WASM module declares. Latency is roughly 3× native (Cranelift-compiled WASM is good but not at parity). Binary cost is substantial: wasmtime + cranelift adds 3–8 MB to whatever's hosting it.

Subprocess and WASM are distinct things. Subprocess is OS-level isolation: full crash isolation, full memory isolation, but the plugin still runs native code with its own credentials. WASM is language-level isolation: no crash isolation in the OS sense (the wasmtime runtime itself is in the host's process), but the WASM module can't make a syscall the host didn't expose, can't read memory the host didn't grant, can't even loop forever (epoch interruption traps it). They're complementary, not redundant.

## What carbon-native has today

Tier 0: in-process, no isolation. The plugin's `.dll` is loaded with `libloading` from an absolute path. Calls are direct. There's no signature check, no symbol-surface walking, no `LoadLibraryExW` hardening, no Hardened Runtime requirement on macOS. The four reference plugins (clipboard, image, audio, fast-math) each run as native code in the host's address space.

This is fine *because* the trust model at v1 is "trusted developer, signed plugins from the developer or vetted third parties" (per `00-the-frame/what-we-are-not.md`). The plugins are first-party; their crashes are bugs to fix, not threats to defend against. The capability system in `permission-model.md` is primarily a *clarity* tool, not an isolation tool.

But "fine for v1" is not "fine for the framework's lifetime." Every framework that started here has eventually had to confront one of:
- A user requesting an untrusted-plugin scenario (extension marketplace, third-party plugins from less-vetted sources).
- A first-party plugin with a known buggy native-library dependency (image decoders are the classic case — every image format library has CVEs from time to time).
- A specific plugin that wants to do something dangerous (run untrusted scripts, interact with hardware drivers) and needs explicit isolation.

The question is whether to design v1 to accommodate those scenarios later without an ABI break, or to commit to in-process and accept the eventual cost of breaking the ABI when we tier up.

## Option A: in-process forever

The simple and honest position. Plugins are in-process; they're trusted; the capability system is a clarity tool plus a defense-in-depth against bugs (a buffer overflow in a plugin can't write to arbitrary paths if it doesn't have `fs.write` capability — but it *can* still write to the heap arbitrarily, so this is partial defense). If untrusted plugins ever become a real requirement, that's a new framework or a new v2 with a new ABI.

**What it buys:**
- Simplest possible ABI. No "isolation" field in the manifest. No subprocess broker code in the host. No shared-memory ring buffers. No serialization-when-isolated branches. The whole tier-up infrastructure doesn't exist.
- Minimum binary size. The kernel doesn't need to embed wasmtime, doesn't need a subprocess-broker layer.
- Easiest to reason about. Plugin authors don't have to think about which calls cost more in which tier.
- Performance never has a tier-up cliff. A `before_paint` plugin pays 100 ns per call regardless of how many plugins are loaded.
- Less surface area to attack. Subprocess brokers and wasmtime runtimes are themselves attack surfaces; not having them means fewer CVEs to track.

**What it costs:**
- Every plugin crash crashes the host. Even the well-behaved ones. A NULL deref in an image decoder takes down the user's app.
- The first request for "support an untrusted plugin marketplace" requires a v2 ABI break to introduce isolation tiers. The dlopen-based v1 ABI doesn't accommodate subprocess plumbing without changes — capability handles, runtime handles, the metric helpers all assume in-process pointers.
- Image decoders, audio decoders, anything that parses bytes from the network — these are exactly the plugins that benefit most from process isolation, and they're plugins we'll want to ship. Without an isolation tier, every CVE in `image` crate or `cpal` becomes a Carbon CVE at full host privilege.
- The "Pulse-Audio CVE history" lesson is real. Pulse-Audio shipped a load-arbitrary-modules-into-the-audio-server architecture, accumulated dozens of CVEs over a decade, and eventually had to be replaced (PipeWire) with a model that better separates concerns. We'd be repeating that.

**What comparable projects do:**
- **Apache modules**: in-process forever in tradition. Modern Apache deployments often offload to fastcgi/wsgi exactly because in-process module bugs were unworkable at scale. The lesson is "in-process is fine for the simple case; the moment you need third-party plugins you need a story."
- **VST3 audio plugins**: in-process; CVE history is non-trivial. Hosts (DAWs) commonly add their own subprocess wrappers (Bitwig, Ableton) for stability, layered on top of the in-process VST3 ABI.
- **Pulse-Audio**: in-process modules; the cautionary tale. Each module crash crashed the audio server.
- **Browser extensions in Firefox v2-era**: in-process; replaced entirely with a WASM-shaped story in WebExtensions because the in-process model couldn't be made safe.

**Effort to ship from current state:** zero. It's where we are. The cost is paid in the future, when the "we should support untrusted plugins" or "image decoder CVE" pressure shows up.

## Option B: tiered from v1, shipped in stages

The triage's recommendation in `_archive/00-triage-synthesis.md§1`. Three tiers, defined now, shipped incrementally:

- **Tier 1 (in-process)**: the v1 default. What we have today, hardened. All four reference plugins; all per-frame plugins (canvas hooks); anything where 50–100 ns per call matters.
- **Tier 2 (subprocess)**: `isolation = "subprocess"` opt-in in `plugin.toml`. Lands in v1.5. For plugins that decode untrusted bytes (image, audio, video decoders parsing internet-sourced data) or wrap legacy C libraries with known CVE histories.
- **Tier 3 (WASM)**: `isolation = "wasm"`. Deferred to v2. Lands only if a marketplace use case actually shows up where third-party untrusted plugins need to run. If it doesn't show up, we never ship tier 3.

The v1 ABI is designed *now* to make tier 2 and tier 3 layer on later without an ABI break. Specifically:

- **Handles only, no raw pointers.** Every long-lived resource crosses the boundary as `Handle<T>` (generation:slot u64), never as a Rust/C pointer. Subprocess plumbing can serialize handle IDs without the data they refer to; in-process and subprocess look the same to the plugin author.
- **No plugin-side closures captured by the host.** The host never holds a function pointer obtained from the plugin past the call that produced it. Subprocess can't pass function pointers; designing this constraint in *now* keeps the in-process path subprocess-ready.
- **Capability tokens, not direct OS handles.** The host hands plugins `CapHandle<T>`; the plugin can't `dup`/`mmap` the underlying resource. Same in both tiers.
- **MessagePack-tagged-union values cross the boundary, not raw structs.** The wire format is identical in-process (where it doesn't actually serialize) and cross-process. Means tier-2 doesn't require an ABI evolution.
- **Per-frame plugins (`before_paint`, `after_paint`) MUST stay in-process forever.** The math from `carbon-ideas/features/performance/06-ipc-and-plugin-boundary.md`: 5 µs subprocess IPC × 10 plugins × 144 fps = 7 ms/frame, half the budget. This is a hard architectural rule, not a performance recommendation.

The plugin author writes their code once. The manifest's `isolation` field tells the host how to load it. The host has two loaders: dlopen (tier 1) and subprocess-fork-with-broker (tier 2). The plugin code is identical in both.

**What it buys:**
- The roadmap accommodates the eventual untrusted-plugin / dangerous-decoder scenarios without an ABI break. Bet 5 in `the-five-load-bearing-bets.md` (stable ABI past v1) is genuinely defensible — we promise stability *because* we designed in the right hooks early, not because we got lucky.
- Real plugins that benefit from subprocess (image, audio decoders) get to opt in when we ship tier 2 in v1.5. CVE-class bugs in those libraries become local to the plugin process.
- The framework gets to advertise "tiered isolation as a roadmap commitment" without shipping the tiers we don't yet need. That's marketing-friendly *and* technically honest.
- A specific risk that disappears: image decoders shipped in the kernel today are a CVE waiting to happen. Once they're a tier-2 plugin, a bug in `image` crate is a plugin crash, not a host RCE.
- The handle discipline benefits in-process too. Hot reload becomes cleaner because handles invalidate predictably; debugging is easier because pointer arithmetic across plugins isn't possible.

**What it costs:**
- The v1 ABI is more constrained. We can't pass `&str` directly across the boundary; every long-lived value goes through a handle. For plugin authors, this is more ceremony than "just call this Rust function."
- The handle machinery is real engineering. `Handle<T>`, `host_alloc`/`host_free`, the per-plugin handle table — these all have to exist and be correct from v1.
- The subprocess broker (when it lands at v1.5) is substantial engineering: shared-memory ring buffers, wakeup eventfd, capability-set serialization, lifecycle parity (suspend/resume/unload work the same in tier 2 as tier 1). About 10 weeks per `_archive/00-triage-synthesis.md§5.C PLG-6`.
- We're committing to maintain two host-side plugin paths from v1.5 onward. The temptation to drop tier 2 if the v1.5 ecosystem is happy with tier 1 is real. Resist or don't, but be honest with ourselves about which.
- WASM at tier 3 is even more substantial — embedding wasmtime is 3–8 MB of binary. Deferring to v2 (or never) is right; we should not promise WASM at v1.5.

**What comparable projects do:**
- **Wasmtime component model**: the modern shape for tier 3. The host imports a WASM component; the component imports nothing it wasn't given. Carbon's tier 3 should match this if it ships.
- **Apple Audio Unit Extensions**: out-of-process audio plugins on macOS, with a broker. The shape Carbon's tier 2 should match.
- **Microsoft App Extensions / AppContainer**: sandboxed extension hosting on Windows. Same idea.
- **Linux dlmopen + namespaces**: load a dso into a separate link map. Useful for tier-1 hardening without a process boundary; might be worth borrowing.
- **Chromium's PPAPI** (deprecated): in-process v-tables with subprocess for "known untrusted." Lots of CVEs early; the lessons informed Mojo, which is the modern Chrome IPC fabric.

**Effort to ship from current state:** medium for v1 (the handle discipline and the manifest field; the actual subprocess loader doesn't ship yet). Large at v1.5 (the subprocess broker is roughly 10 weeks). Very large at v2 if WASM lands (wasmtime integration is months).

## Option C: tier 2 only at v1.5, never tier 3

The pragmatic middle. Commit to in-process (tier 1) at v1 and subprocess (tier 2) at v1.5; explicitly **never** ship a WASM tier. The reasoning: WASM is the right shape for browser-style "load a plugin from any URL" trust models, but Carbon's threat model is "signed plugins from a trust root the user established at install time." Subprocess gets us crash isolation; signing gets us provenance; we don't actually need the WASM sandbox.

This is what `_archive/00-triage-synthesis.md§2.5` decided in practice ("WASM tier IF a marketplace use case lands. If it doesn't, we never ship tier 3"). Option C makes the "if-it-doesn't-show-up-we-never-ship-it" position explicit rather than deferred.

**What it buys:**
- Honesty about scope. We're saying out loud: "Carbon-native is a desktop framework for a small ecosystem of trusted-publisher plugins. We don't intend to compete with browsers as a sandbox runtime."
- Avoids the binary-size hit of embedding wasmtime. The kernel stays small forever; the canvas plugin doesn't grow into a wasmtime host.
- Avoids the operational complexity of three tiers. Two tiers is enough — the choice "in-process or subprocess" is binary; "in-process or subprocess or WASM" forces every plugin author to think about three trust models.
- Concentrates engineering effort. The tier-2 subprocess broker gets all the polish; we don't half-build a WASM tier we haven't validated demand for.

**What it costs:**
- We close a door. If a marketplace use case for untrusted plugins genuinely lands later, we have to either build tier 3 against a now-frozen ABI (potentially expensive) or refuse to support that use case (potentially blocking adoption).
- The marketing posture is narrower. "Carbon supports tier-1 and tier-2 plugins" is less impressive than "Carbon supports tier-1, tier-2, and WASM plugins."
- Some plugin authors may want WASM specifically (it's a portable target; same WASM module runs on every platform with no recompilation). Saying no to WASM means saying no to those authors.

**What comparable projects do:**
- **VS Code**: the closest comparable. VS Code extensions run in a separate process (Extension Host), not in the renderer. No WASM tier. Has a thriving extension ecosystem. The proof point for "subprocess-only is enough for a successful extension model."
- **Sublime Text**: extensions run in the host's Python interpreter; no isolation. The opposite end of the spectrum.
- **Audacity, REAPER**, etc.: VST3 in-process; some apps add their own subprocess wrappers; no WASM.

**Effort to ship from current state:** same as B at v1.0 (the constraints on the v1 ABI are identical). At v1.5 the subprocess broker lands. v2 doesn't grow a WASM tier; the kernel never embeds wasmtime.

## What constraints v1 puts on the design either way

This is worth stating carefully. Whether you pick A, B, or C, the v1 design constraints are *almost identical* — the difference is whether the design is *also* designed to accommodate tier 2 / tier 3 later.

The constraints below are non-negotiable in B and C, and are recommended even in A:

- **Handle discipline.** No raw pointers in the ABI; long-lived resources cross as `Handle<T>`. This is good design regardless of tiering — it makes hot reload safer (handles can invalidate cleanly) and makes leak detection possible.
- **No plugin closures captured by the host.** Same reasoning; cleaner regardless.
- **Capability tokens, not OS handles.** Defense-in-depth even in tier 1.
- **Per-frame plugins documented as in-process-only forever.** This is a performance constraint, not a tier constraint; it applies regardless.
- **MessagePack-tagged-union for cross-boundary values.** In tier 1 they don't actually serialize (the host and plugin share a value model); in tier 2 they do. Same wire shape either way.

The differences are smaller than they look:

- **Manifest `isolation` field**: present in B and C, absent in A. A 30-character addition to `plugin.toml` parsing.
- **Subprocess broker code in the host**: present in B and C at v1.5, absent in A.
- **WASM tier promise**: vague in A and B, explicit "never" in C.

So the cost of "designing for tiers from v1" is mostly a discipline cost on the in-process ABI, not a code-size or shipping cost.

## Why per-frame plugins are non-negotiably in-process

The math, restated from `carbon-ideas/features/performance/06-ipc-and-plugin-boundary.md`:

- Subprocess IPC round-trip (shared-memory ring + eventfd wakeup): ~5 µs.
- Per frame at 144 Hz: 6.94 ms total budget.
- 10 active per-frame plugins (canvas + animation + scroll + ...) × 5 µs = 50 µs… per call, × 2 calls per plugin per frame (before and after paint) = 100 µs. Manageable but starting to bite.
- Worst case with 20 plugins active: 200 µs per frame, ~3% of budget. Still tolerable but no longer "free."
- At 60 Hz: 16.67 ms budget; 200 µs is 1.2%. Definitely tolerable.

But: subprocess tier is for *untrusted* plugins, which categorically don't include `before_paint` callbacks. A `before_paint` plugin is doing per-frame work that's tightly coupled to the renderer's state — paints, layout queries, scene-graph mutations. None of that should be untrusted; it's all tightly coupled to the host's frame loop. The constraint "per-frame is in-process forever" matches both the latency math and the trust model.

The implication: tier 2 plugins don't get `before_paint` / `after_paint` hooks. The v-table fields are present (the plugin can fill them in), but the host refuses to call them when `isolation = "subprocess"`. Plugin authors who want both per-frame work and isolation have to factor their plugin into two — a thin in-process per-frame shim and a tier-2 subprocess for the heavy work.

## Comparison table

| Dimension | A: in-process forever | B: tiered (1, 2 at v1.5, 3 at v2 if needed) | C: tiered (1, 2 at v1.5, never 3) |
|---|---|---|---|
| v1 ABI complexity | low | medium (handle discipline) | medium (handle discipline) |
| v1 binary size | minimum | minimum at v1, +negligible | same as B |
| v1.5 effort | 0 | ~10 weeks (subprocess broker) | same as B |
| v2 effort for WASM | n/a (would need full ABI break) | months (wasmtime integration) | 0 (we don't ship it) |
| Crash isolation for image decoders | none | yes at v1.5 | yes at v1.5 |
| Untrusted-marketplace story | requires v2 ABI break | accommodated at v2 | not supported |
| Per-frame plugin perf | 100 ns/call always | 100 ns/call always | 100 ns/call always |
| Match VS Code extension shape | no (VS Code is subprocess) | yes (eventually) | yes (eventually) |
| Match browser-extension shape | no | yes (at v2) | no |
| Marketing posture | narrow | tiered, expansive | tiered, focused |
| Risk of overbuild | low | medium | low |
| Risk of underbuild | high (cornering ourselves) | low | medium (no WASM exit) |

## What you're actually picking between

The question splits into two:

1. **Do we plumb the handle discipline into the v1 ABI now, even if subprocess never ships?** This is mostly about whether we want to keep the option open. Cost is small; benefit is real even in pure tier-1 (cleaner hot reload, leak detection, type-tagged dispatch).
2. **Do we commit to ever shipping WASM (tier 3)?** This is about the marketplace ambition. WASM is right if "untrusted third-party plugins" is on the eventual roadmap; it's wrong if Carbon stays in the trusted-publisher world.

Option A says no to both. Option B says yes to (1), maybe to (2). Option C says yes to (1), explicit no to (2).

The case for A is "we don't actually need any of this; ship simpler." The case against A is bet-5 risk: we promise plugin ABI stability past v1, and the moment someone files a CVE in `image` crate we'd have to either break the ABI or accept the kernel exposing the CVE.

The case for B is "keep doors open; we don't know what marketplace shape will emerge." The case against B is "promising WASM if-needed without committing means we accumulate undefined-behavior promises."

The case for C is "be honest: subprocess solves the real problem; WASM solves a problem we don't have." The case against C is "we'd be wrong if a marketplace use case emerges."

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **option C, with the explicit "never tier 3" commitment as a guardrail.**

The reasoning: option B's ambiguity is the worst feature of B. "We might ship WASM if a marketplace use case lands" is a promise that's hard to deny later when someone wants it; option C's explicit "no, the design is for trusted-publisher plugins, untrusted is not our market" is more honest. If a marketplace use case really lands later, that's a v3+ conversation — quite possibly justifying a new ABI version or a new framework entirely. We don't owe the future ourselves WASM compatibility now.

The handle discipline and tier-2 plumbing in option C buys what we actually need (crash isolation for known-risky plugins like image decoders) without paying for what we don't need (binary size for wasmtime, tri-tier mental model for plugin authors). The 1.5 MB kernel budget is bet 1, and embedding wasmtime breaks it.

Option A is the cheapest now and the most expensive in three years. The first CVE in `image` crate that affects a Carbon plugin will force the conversation; better to design for it from v1.

Option B is defensible if you genuinely want to keep the WASM door open for a marketplace future. It's the most flexible end-state. But "flexible" usually means "not actually committed," which is the failure mode of bet 5.

But the call is yours. Tell me which, and I'll wire the handle discipline into abi-design.md (specifically the `Handle<T>` definitions and the "no plugin closures" rule), the `isolation` field into permission-model.md and distribution-format.md, and the tier-up roadmap into `_archive/00-triage-synthesis.md` v2.

## Open sub-questions

Whatever you pick, these need answers downstream:

1. **What's the default `isolation` value for new plugins created with `carbon plugin create`?** Probably `inprocess` (tier 1) for now, with a comment explaining when to opt into tier 2. Tauri-shape default-to-strict makes this `subprocess` if we go very security-forward; default-to-fast makes it `inprocess`.
2. **How does tier-2 lifecycle parity work?** `on_ready/suspend/resume/unload` work identically across tiers; `before_paint/after_paint` are tier-1-only by construction. Need to spell out the table in `hot-reload.md` and the SDK docs.
3. **What's the tier-2 startup cost?** Forking a child, setting up shared-memory rings, passing the capability set, calling `entry` cross-process — probably 50–200 ms. Acceptable for one-time loads; problematic if the user installs five tier-2 plugins. Worth measuring early.
4. **Crash recovery for tier 2.** When a tier-2 plugin's process exits, do we auto-restart? With backoff? The triage suggests "auto-restart with backoff to avoid crashloops as a DoS." Need to spec the policy.
5. **Hot reload of tier-2 plugins.** Killing the subprocess and respawning is trivial; preserving state across the kill via `Persist` is the same machinery as tier 1. Should work; needs to be tested and documented.

These can wait until you've picked a tier model.
