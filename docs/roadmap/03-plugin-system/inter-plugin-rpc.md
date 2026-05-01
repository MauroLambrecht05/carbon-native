# Choice: do plugins call each other directly, and if so under what discipline?

A Carbon app may load several plugins. Sometimes one plugin's command would naturally call into another — an `auth` plugin that needs to query a `db` plugin for users; a `notifications` plugin that wants to emit through a `desktop-toast` plugin's vendor-specific channel; a `report-export` plugin that consumes events from a `metrics` plugin. The question is whether the framework supports plugin-to-plugin calls as a first-class feature, and if so, what the discipline looks like to keep the call graph from becoming a maintenance nightmare.

This is a CHOICE file. The source material in `carbon-ideas/SDK/docs/08-inter-plugin-rpc.md` describes a specific shape (host-mediated, capability-gated, cycle-detected via 64-bit `trace_id`) and assumes inter-plugin RPC ships in v1. The triage and the broader bet 5 (stable ABI past v1) suggest a more cautious stance — every feature shipped in v1 is one we have to support stably from v1 onward. There's a real argument for deferring inter-plugin RPC to v1.5 or never, and shipping v1 with the simpler "plugins talk to TS, TS orchestrates" model.

This document lays out three options, what each one buys, what each one costs, what comparable projects have done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into the closed-kind set in `permission-model.md` (whether `rpc.call` exists at v1), into the v-table shape in `abi-design.md` (whether `host->invoke` accepts plugin-to-plugin calls), and into the documentation hierarchy.

## What inter-plugin RPC actually means

Concretely, the question is whether this code compiles in a v1 plugin's source:

```rust
#[command]
fn login(call: &Call, args: LoginArgs) -> Result<Session> {
    let user: User = call.invoke("db::find_user", &args.email)?.await?;
    let session = sessions::create(&user)?;
    Ok(session)
}
```

The `call.invoke("db::find_user", ...)` reaches across the plugin boundary into a different plugin loaded in the same host. Without inter-plugin RPC, the equivalent has to go through TS:

```ts
// in the app's TS code
const user = await invoke("db::find_user", { email });
const session = await invoke("auth::create_session", { user });
```

The TS path is a hub-and-spoke model: every plugin call originates from TS, terminates in a plugin, and any cross-plugin work is orchestrated by the TS layer in between. The direct path is plugin-to-plugin: one plugin's command can invoke another plugin's command without TS mediation.

Both are valid models. The choice is whether to support both, only the hub-and-spoke, or both with strong constraints on the direct path.

## What carbon-native has today

There's no inter-plugin RPC mechanism. The plugin loader exposes per-plugin command tables; the JS-side `nova.invoke("plugin::cmd", args)` reaches into a plugin's command table; nothing crosses between plugins.

In practice, the four reference plugins (clipboard, image, audio, fast-math) are independent — none of them calls another. The question of inter-plugin RPC is therefore a hypothetical for v1: nobody in the v1 codebase needs it. The decision is about whether to support a use case that may emerge.

## Option A: ship inter-plugin RPC in v1, host-mediated, cycle-detected

The shape from `carbon-ideas/SDK/docs/08-inter-plugin-rpc.md`. Plugins can call each other's commands using the same `<plugin>::<cmd>` addressing TS uses. The host's IPC router treats a plugin-originated invoke the same as a TS-originated one, modulo permission checks and cycle detection.

The discipline:

- **Permission gate.** A plugin may invoke another plugin only if it holds the `rpc.call` capability for that target, declared in `plugin.toml` and granted in `carbon.toml`:

```toml
# auth/plugin.toml
[[permissions.required]]
kind = "rpc.call"
targets = ["db::find_user", "db::insert_session"]
```

The grant is in `carbon.config.ts`. The callee doesn't grant anything reciprocally; it's a callee, not a caller. But the callee can refuse a particular caller via `Call::caller()`.

- **Host-mediated only.** The plugin's `call.invoke("db::find_user", ...)` does not directly call into the db plugin's address space. It goes through the host's `host->invoke` v-table function. The host looks up the target plugin, validates the caller's `rpc.call` capability, marshalls the arguments through the same MessagePack path the TS side uses, dispatches to the target's command table, marshals the response back. No function pointers cross the plugin-to-plugin boundary.
- **Cycle detection via 64-bit `trace_id`.** The host stamps every invoke with a unique trace_id and a chain of plugin names. If a plugin appears twice in the chain (A calls B which calls A, even on a different command), the host returns `kind: "rpc_cycle"` immediately. The chain length is capped at 8; exceeding it is the same error.
- **Re-entrancy is allowed.** A plugin's command queue is not held exclusively while waiting on an outbound RPC. The runtime drives the queue concurrently via tokio tasks, so a recursive call resolves like any other.
- **No direct function-pointer passes.** The host never gives plugin A a function pointer into plugin B's code. Everything goes through `host->invoke`. This is what makes inter-plugin RPC compatible with the hot-reload story (`hot-reload.md`) — when plugin B reloads, plugin A's "reference" to B is the host's routing table, which the host updates atomically; A doesn't have a stale function pointer that needs invalidating.

**What it buys:**
- Plugin authors can build "library" plugins consumed by other plugins. A `db` plugin can be consumed by `auth`, `metrics`, and `report-export`; a `crypto` plugin can be consumed by anything needing primitives. The composition pattern is genuinely useful.
- Avoids the hub-and-spoke wire-roundtrip cost. A plugin-to-plugin call doesn't have to bounce through TS, which would add an IPC roundtrip's worth of latency (5–20 µs) per cross-plugin call.
- The permission gate makes RPC opt-in for both parties. A callee learns of a caller only when invoked; a caller can't reach a target it didn't declare.
- Cycle detection prevents the most obvious deadlock; the cap on chain length prevents pathological depth. The discipline is simple enough to implement correctly the first time.
- Maps onto a plausible v2 marketplace shape — third-party plugins compose with first-party ones via a documented RPC interface.

**What it costs:**
- It's a feature shipped in v1 that the four reference plugins don't need. The cost of maintaining it goes on the v1 ABI's permanent ledger.
- The capability surface grows. `rpc.call` is one more closed-set kind in `permission-model.md`; the lockfile records each plugin's RPC targets; the audit story has another column.
- The cycle detector is correct but never trivially so. Bugs in the detector are subtle (a long-chain false negative; a false positive that breaks legitimate recursion). The test surface is real.
- Two plugins coupled via RPC develop an *implicit* version dependency. Plugin A calls `db::find_user` expecting `User { id, email, name }`; if `db` ships a new version that renames `email` to `email_address`, A breaks at runtime in a way no compiler caught. The SDK doc proposes a `<name>-types` types-only crate convention, but that's plugin-author discipline, not framework enforcement.
- The host's invoke router becomes a perf-sensitive component. Per-call cost is roughly the same as a TS-to-plugin call (a few µs), which is fine for control flow but starts to matter if plugins begin treating RPC as a hot path. Documenting "RPC is for control flow, not hot loops" is a real ongoing effort.
- Hot reload semantics get more complex. When plugin B reloads, plugin A's in-flight RPCs to B have to be cancelled or fail with `kind: "stale_reload"`; the host's bookkeeping has to track who's calling whom.

**What comparable projects do:**
- **VS Code extensions:** can't directly call each other. Communication is via VS Code's API surface, which exposes `vscode.commands.executeCommand("ext.id.command")` — host-mediated, similar to option A's shape. VS Code's extension ecosystem has thousands of extensions and the host-mediated dispatcher works fine.
- **Electron:** apps can have multiple renderer processes; communication between them goes through the main process via IPC. Same hub-and-spoke pattern. No direct renderer-to-renderer; everything through main.
- **Chrome extensions:** content scripts and background scripts talk via `chrome.runtime.sendMessage`, a host-mediated channel. Cross-extension communication exists (`chrome.runtime.connect` to a different extension's id) but is rare and discouraged.
- **PostgreSQL extensions:** can call each other's exported functions via SQL (through the engine's catalog). It works, but the coupling story has been a source of operational pain; major-version PostgreSQL upgrades often break extensions because of inter-extension function calls that didn't survive.
- **VST3 audio plugins:** generally don't call each other. The host (DAW) is the hub.

The pattern across successful long-lived ecosystems is "host-mediated dispatch, opt-in permission, no direct function pointers." Option A is exactly that.

**Effort to ship from current state:** medium. About 4–5 weeks per `_archive/00-triage-synthesis.md`'s estimate (which doesn't separate this from the broader plugin work, but it's roughly that bucket):
- Add `host->invoke` to the v-table; route to the target plugin's command table. ~1 week.
- Wire the permission gate into the closed-kind set. ~1 week.
- Implement the cycle detector with `trace_id` plumbing. ~1 week.
- Test surface: cycle detection, permission denial, depth limit, hot reload during in-flight RPC. ~2 weeks.

## Option B: defer to v1.5; v1 is hub-and-spoke only

Don't ship inter-plugin RPC at v1. Plugins talk to TS; TS orchestrates anything that needs cross-plugin work. The `rpc.call` capability doesn't exist in the v1 closed-kind set. The host's v-table doesn't include `host->invoke` for plugin-to-plugin (it includes only the "ts is calling" path, which is what the JS engine uses).

If a use case for inter-plugin RPC genuinely emerges before v1.5, we ship it then — at which point we know what the actual call shapes are, what permissions are needed, and what depth/cycle policy works for real plugins rather than hypothetical ones. The v1.5 shipment slots in additively (new capability kind, new v-table function — both compatible with our additive-only `struct_size` discipline per `versioning-policy.md`).

**What it buys:**
- v1's ABI is smaller. One fewer feature on the permanent commitment ledger. The simpler the ABI at v1, the more confidence we have in not having to bump it for years.
- Forces the hub-and-spoke pattern, which is genuinely fine for most plugin compositions. Two plugins that need to coordinate can do so through TS code orchestrating both.
- The four reference plugins don't need RPC; deferring costs nothing observable at v1.0.
- Avoids designing the cycle-detection and permission-gate machinery without real-world plugin shapes to inform the design. Whatever we design today is half-guessed; whatever we design in v1.5 with actual usage data is grounded.
- Keeps the v1.0 testing surface simpler. One less feature to integration-test, one less failure mode to document.
- If we ever decide we don't actually need inter-plugin RPC even at v1.5 (because hub-and-spoke turned out to be sufficient), we've avoided shipping a feature that nobody uses but everyone has to maintain.

**What it costs:**
- Plugins that would naturally compose lose the most efficient path. A use case where plugin A calls plugin B at high frequency pays the TS roundtrip cost (5–20 µs) on every call. For control flow this is fine; for anything resembling a hot path, it adds up.
- The "library plugin" pattern (a `db` plugin used by three others) requires TS to mediate. The TS code that orchestrates `db.findUser → auth.createSession` is more verbose than the inline plugin-side `call.invoke` would be.
- Plugin authors who write Carbon-the-extensibility-platform plugins from existing ecosystems (VS Code, Tauri 2) may expect inter-plugin RPC to exist at v1.0 and be confused when it doesn't. Docs need to explain the hub-and-spoke pattern explicitly.
- Adds a v1.5 commitment that we now have to deliver on. Deferred features have a way of staying deferred.
- The TS-orchestrated pattern has its own ergonomic issues: a TS function that's "the orchestrator for `auth.login`" lives in TS code and isn't bundled with the auth plugin. Plugin authors who want to ship a self-contained plugin that does its own composition can't.

**What comparable projects do:**
- **Many Electron apps:** never use inter-renderer IPC; everything goes through main. Works fine for most apps.
- **Tauri 1 → 2:** Tauri 1 had no inter-plugin mechanism; everything went through the TS frontend. Tauri 2 added a more decoupled shape with per-plugin permissions, but plugin-to-plugin RPC is still relatively unusual; most plugins are leaves.
- **Bun's plugin model:** plugins are JS or napi-rs; they compose by JS importing them. There's no native plugin-to-native-plugin RPC because native plugins are loaded by the JS host directly.
- **Deno extensions:** Rust extensions don't directly call each other; they're composed by the JS layer.

The pattern across modern desktop frameworks is "v1 is hub-and-spoke; anything more is added later if needed." Most ecosystems get to "needed" eventually, but most also discover that the patterns they thought needed inter-plugin RPC are actually fine via TS orchestration.

**Effort to ship from current state:** zero at v1.0 (the feature is deferred). At v1.5, add it incrementally — about the same 4–5 weeks as option A, paid later, with the benefit of real usage data informing the design.

## Option C: never ship inter-plugin RPC

The hard stance: Carbon plugins are leaves. They don't call each other, ever, regardless of version. All cross-plugin coordination goes through TS. The `rpc.call` capability never enters the closed-kind set; the v-table never includes `host->invoke` for plugin-to-plugin; the docs explicitly say "plugins are leaves; orchestrate in TS."

This is option B's tail extended to "no, really, never." The reasoning: every framework that has inter-plugin RPC develops a complexity nightmare around it — implicit version dependencies, cycle bugs, perf foot-guns, hot-reload edge cases. The cleanest answer is to refuse the feature outright and force the hub-and-spoke model.

**What it buys:**
- Carbon plugins stay simple, leaf-like, individually auditable. The capability story is bounded: each plugin's permissions are about what it does, not who it calls.
- The host's v-table never grows the `invoke` function for plugin-to-plugin. The ABI is permanently simpler.
- Plugin authors can't write subtly-coupled plugin pairs. If you want two pieces of code to be tightly coupled, write one plugin, not two.
- The marketplace story is cleaner. A plugin in the marketplace stands alone; you don't need to install three plugins that depend on each other.
- The mental model for plugin authors is one-dimensional. "What does my plugin do? What permissions does it need?" — not "What does my plugin do, what permissions does it need, what other plugins does it call, what permissions does it need for those calls?"

**What it costs:**
- Closes a real use case. "I want a `db` plugin reused by `auth` and `metrics`" is a legitimate composition pattern; option C says "no, write three integrations in TS or write one larger plugin."
- The "library plugin" pattern is dead by design. Plugin reuse happens at the source level (shared crates) rather than at the runtime level (shared plugins).
- TS-orchestration ergonomics are forced even when they don't fit. Some compositions are genuinely awkward in TS (state machines that span multiple plugins; back-and-forth conversation patterns). Those become harder.
- We're saying no to a feature that experienced framework authors have been asking for since the design started. The "inter-plugin RPC is foundational" intuition isn't crazy; we'd be betting against it.
- If we discover later that the use cases really require RPC, retrofitting is ABI-additive (a new capability kind, a new v-table field) but conceptually a reversal — we've been telling plugin authors "no" for years and now we're saying "yes."

**What comparable projects do:**
- No major framework explicitly forbids inter-plugin RPC the way option C does. Most either ship it or punt the question.
- **Pulse Audio modules:** in-process, can call each other; the resulting tight coupling was part of why Pulse Audio's architecture became hard to maintain. PipeWire (its replacement) has a more host-mediated discipline. The lesson is "uncontrolled inter-plugin coupling is bad," not "don't ship inter-plugin RPC at all."
- **Wasmtime components:** the component model lets components import each other's interfaces. It's the modern "yes" answer to inter-plugin RPC, with strong type discipline. Carbon's tier-3 future would match this if we ever ship it.

There isn't a major precedent for "permanently no inter-plugin RPC." The closest is small frameworks where plugins are genuinely simple leaves and nobody asks for it.

**Effort to ship from current state:** zero, forever.

## What v1's actual reference plugins need

The four reference plugins at v1 are `carbon-clipboard`, `carbon-image`, `carbon-audio`, and `carbon-fast-math`. None of them calls another. None of them needs to. Their compositions are TS-orchestrated by design — the app calls clipboard for a user-pasted string, runs some logic, displays via an image plugin if needed.

This means the v1 *actual* requirement for inter-plugin RPC is zero. The argument for shipping it isn't "v1 needs it" but "v1 should establish the discipline so the v1.5 marketplace plugins compose well."

The counter-argument is that we don't yet know what the v1.5 marketplace plugins will look like. Designing the RPC shape today is guessing. Designing it later, after we've seen what plugins external authors actually ship, is grounded.

## What this connects to

Inter-plugin RPC's design intersects with several other decisions:

- **`permission-model.md`** — whether `rpc.call` is in the closed-kind set. If we ship at v1 (option A), it's in. If we defer (option B), it's added at v1.5 when the feature ships. If we never (option C), it's never in.
- **`abi-design.md`** — whether `host->invoke` accepts plugin-to-plugin calls. The v-table field exists for TS-to-plugin regardless; the question is whether a plugin can call it with itself as caller.
- **`hot-reload.md`** — when plugin B reloads, what happens to in-flight calls from plugin A. Option A specifies cancel-with-reason; options B and C don't have to think about it.
- **`marketplace-shape.md`** — whether the marketplace lists "library plugins" as a category. Only matters if RPC exists.
- **`carbon-ideas/SDK/docs/08-inter-plugin-rpc.md`** — the source doc assumes option A. If you pick B or C, that doc gets reframed or shelved.

## Comparison table

| Dimension | A: ship in v1 | B: defer to v1.5 | C: never |
|---|---|---|---|
| v1.0 effort | ~4–5 weeks | 0 | 0 |
| v1.0 ABI surface | larger | smaller | permanently smaller |
| Plugin author ergonomics for cross-plugin work | direct call | TS-mediated | TS-mediated forever |
| Library-plugin pattern enabled | yes | yes (at v1.5) | no |
| Hot-reload edge cases | needs handling | deferred | n/a |
| Cycle/depth bugs surface | from v1.0 | from v1.5 | n/a |
| Perf cost for cross-plugin call | µs (host-mediated) | µs+TS roundtrip | µs+TS roundtrip |
| Match to the four reference plugins' needs | overengineering | exactly right | exactly right |
| Match to the SDK doc's assumption | yes | partial (deferred) | contradicts |
| Risk of unused feature | medium (v1 features that nobody uses) | low | none |
| Risk of missing feature | low | medium | medium-high |

## What you're actually picking between

The real questions are two:

1. **Do we ship inter-plugin RPC at v1 even though no v1 plugin uses it?** This is the option-A-vs-B question. If yes, we get the feature ready for the v1.5 marketplace; if no, we save v1 effort and design later.
2. **Do we leave the door permanently open or close it?** This is the B-vs-C question. If we leave the door open (B), we're committed to delivering the feature in v1.5 if pressure builds; if we close it (C), we're committed to "plugins are leaves, end of story."

Most thoughtful arguments lean toward B. Option A is overengineering for what v1 actually needs; option C is over-restricting against use cases that may emerge. Option B is the calibrated middle: defer until we have data, leave the option open for when data arrives.

Option A's case: ship it now, get the discipline right while the codebase is small. The cycle detector and permission gate are easier to design when the only callers are the four reference plugins than when they're a hundred third-party plugins all relying on the existing shape. If we're going to ship RPC anyway in v1.5, doing it in v1 means we've exercised it in production for six months by v1.5 release.

Option C's case: every framework that ships inter-plugin RPC eventually regrets it. The complexity, the coupling, the perf foot-guns — these are well-documented. Carbon's value proposition is small kernel, leaf plugins; inter-plugin RPC compromises the leaf-plugin model for incremental gains. Be brave; say no permanently.

Option B's case: the data we'd need to design RPC well doesn't exist yet. Ship v1 without it; observe what plugin compositions emerge; design RPC at v1.5 with concrete shapes to point at. The cost of shipping later is one feature in v1.5 release notes; the cost of shipping now is committing to a shape we guessed.

## Prior-art summary by precedent

- **Want to match VS Code:** option A. VS Code's host-mediated `executeCommand` is exactly option A's shape, and VS Code's extension ecosystem is the proof point that the pattern works at scale.
- **Want to match Tauri 2:** option B. Tauri 2 has the v1-shape of "plugins compose minimally; TS orchestrates"; their roadmap discusses cross-plugin coordination as a future addition.
- **Want to match Wasmtime components:** option A, with stronger type discipline. The component model treats inter-component calls as first-class.
- **Want to match Pulse Audio's failure mode:** option A done badly. The lesson is option-A-with-strong-discipline, not option C.
- **Want to match Bun's leaf-plugin model:** option B or C.

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **option B, with v1 deferring inter-plugin RPC and v1.5 adding it if pressure has built.**

The reasoning: v1's reference plugins don't need it. The pressure to add it will come (or not) based on what marketplace plugins look like in v1.5. Designing it now is guessing; designing it then is grounded. The cost of deferring is one feature in v1.5 release notes. The cost of shipping option A now is committing to a shape that may turn out to be wrong by v1.5.

Option A is defensible if you're confident inter-plugin RPC will be needed and you want the discipline to be in place before external plugin authors start composing freely. The cycle detector and the permission gate are right today, and exercising them through v1's shipping period catches design mistakes earlier.

Option C is defensible if you specifically want to bet against inter-plugin RPC as a category. The complexity-avoidance argument is real. But "permanently never" is a strong claim, and pre-v1 is a bad time to make strong claims about the shape of an ecosystem that doesn't exist yet.

But the call is yours. Tell me your pick and I'll wire the closed-kind set, the v-table shape, and the SDK doc index accordingly.

## Open sub-questions

Whatever you pick, these need answers downstream:

1. **What's the addressing convention for inter-plugin calls?** `<plugin>::<command>` is the SDK doc's choice and matches TS's invocation pattern. Worth confirming this is the canonical syntax everywhere in the framework.
2. **If we ship at v1 (option A), what's the cycle-detector's exact behaviour at the depth limit?** Refuse with `rpc_cycle` and surface the chain; or refuse with a separate `rpc_depth_exceeded` kind. The SDK doc conflates them; worth separating for diagnostics.
3. **If we defer (option B), what's the v1 documentation for plugin authors who ask "how do I have plugin A use plugin B?"** The hub-and-spoke pattern needs an explicit how-to with example code. This is dev-experience polish that doesn't exist today.
4. **For options A and B, is there a streaming variant?** A plugin that wants to consume an event stream from another plugin (instead of one-shot RPC) needs a different mechanism. Worth specifying alongside the request/response shape.
5. **For all options, what's the policy on plugin-to-host-helper calls vs. plugin-to-plugin?** A plugin calling `host->log` is fundamental; a plugin calling another plugin's `log` extension is RPC. The boundary needs to be explicit so plugin authors understand which v-table field they're using.
