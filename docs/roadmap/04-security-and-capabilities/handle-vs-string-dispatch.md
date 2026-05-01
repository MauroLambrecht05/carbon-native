# Choice: handle-table dispatch vs string-keyed dispatch (and the per-call HMAC trap)

This is the load-bearing performance decision in the security epic. Every other choice about capabilities — codegen, scopes, lockfile — is downstream of this one, because if the per-call cap check is slow, the whole pitch about "security without paying perf" collapses, and we become a slower Tauri with extra ceremony.

The decision is also where the source material is most internally inconsistent. `features/security/06-ipc-protocol-security.md` proposes per-call HMAC over an authenticated channel keyed by a session secret derived via a Noise IK handshake. Pasted out of context, that proposal is a state-of-the-art Chromium-mojo-style design. Pasted into our context — *in-process* IPC where both ends are inside the same address space and the threat model is "trusted developer + signed plugins" — it would 5–10× the per-call cost and gain us nothing the integer-indexed handle table doesn't already give us. The triage in `_archive/00-triage-synthesis.md` (decision 2.14, guardrail G20) flagged this. This file lays out the options so the rejection of HMAC-over-in-process is defensible rather than a footnote.

This document lays out the three real options, what each one buys, what each one costs, what comparable projects have done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into `capability-codegen.md`, `permission-lockfile.md`, and the relevant files in `03-plugin-system/`.

## What the dispatch actually has to do

Before evaluating options, get clear on the workload. A capability check, on every invocation of a `#[command]`, has to:

1. **Identify the calling realm.** Which JS realm or plugin instance is this call coming from? In v1, this is one realm per plugin and one realm per app; in v2 it might be one per window. The realm-id is carried in the IPC frame for cross-process calls and on the stack for in-process calls.
2. **Look up the realm's capability table.** A small data structure (a `Capabilities` struct) that holds the set of caps this realm has been granted.
3. **Check that the table has the capability the command requires.** Either a bitset bit, a hashmap entry, or some equivalent.
4. **Look up the authority (the scoped object) for that capability.** Each granted capability has an associated scope (path glob, URL prefix, mime list); the authority is the precompiled form.
5. **Run the scope check.** Match the command's operation argument against the authority's scope.

Steps 1, 2, 4 are constant-cost lookups that can be made very cheap if the data structures are right. Step 3 is the one where the choice between integer-indexed and string-keyed bites. Step 5 is intrinsically variable-cost (a glob match is around 100 ns; a URL prefix match is around 50 ns) and not really affected by the dispatch shape.

The call rate matters. On a typical reactive frame in carbon-native, an effect runs, computes a derived signal, and *might* call a `#[command]` to read state from a plugin. The peak call rate is dominated by per-frame signals: a 144 Hz frame doing a few thousand cap checks per frame is around 144,000 / 432,000 calls per second peak, not millions. But on a busy frame doing a re-layout, the cap-check rate inside the layout pass (every paint operation that reads a sized image, every text run that fetches a font glyph) can spike to 50,000 / 200,000 calls per frame. That's where the 30 ns vs 1 ns difference becomes a real fraction of frame budget instead of noise.

## What carbon-native has today

The current dispatcher is string-keyed. A plugin's `Invoke` frame carries `addr: "<plugin>::<command>"` as a string; the host parses it, looks up the command in a `HashMap<String, CommandHandler>`, decodes the args, and calls the handler. Capability check today is "does the plugin have the string `clipboard` in its grant set?" — a `HashSet<String>::contains` plus a hash of the candidate string. That's about 30–60 ns per check on warm data. There is no per-realm scoping (capabilities are global to the loaded plugin set). There is no per-call HMAC.

This is the same shape Tauri uses; it works fine for Tauri because Tauri's call rate from JS to Rust is low (tens to hundreds per frame, not tens of thousands). It also works *fine* for carbon-native today, in absolute terms — 60 ns × 10,000 calls/sec is 0.6 ms/sec of overhead, which is measurable but not catastrophic. The reason to change isn't "the current code is broken"; the reason is that we're committing to per-call cap checks as a structural property of the runtime, and the cumulative cost of those checks at the rates we want to support (50k+/sec on a busy paint frame) is real.

## Option A: integer-indexed handle table (with bitset gate)

The cap-id is an integer (`u32`) interned at codegen time. The realm's cap table is a `BitSet` of cap-id bits (membership = ~1 ns) plus a `Vec<Authority>` indexed by cap-id (lookup = ~1 ns). Every `#[command]` is generated with the cap-id baked in as a `const`; the generated dispatcher reads `realm.caps.bitset.contains(CAP_FS_READ)` (1 ns), then `&realm.caps.authorities[CAP_FS_READ as usize]` (1 ns), then runs the scope check. Total: 2 ns + scope cost.

**What it buys:**
- Per-call enforcement is genuinely free at the rates we care about. 200,000 cap checks per frame is 400 µs of overhead, well under the frame budget.
- The codegen specs the cap-id at compile time, so there's no runtime resolution from name to id; the cap-id is a constant. This is also the integer-cap-id pattern used in Capsicum, Fuchsia, seL4, and macOS XPC.
- Capability sprawl is structurally checked: the cap-id space is finite (we bake the size in at codegen), so adding a new capability means adding a new id, which requires a code change, which goes through PR review. No accidental wildcard.
- Per-realm tables are cheap. Each realm has its own `BitSet` and `Vec<Authority>`; switching realms is a pointer swap. This makes per-window scoping (v2) free at the runtime layer.
- Eliminates a class of bugs: typo-squatting in command names, namespace confusion (`plugin1::cmd` vs `plugin2::cmd` when one is malicious), case-insensitive comparison mistakes — all gone because there's no string comparison happening.

**What it costs:**
- Cap-ids are stable integers, so adding a capability between minor versions has to be additive (append to the id space, never reorder). Same constraint as ABI struct-field ordering.
- The codegen has to know all cap-ids at compile time. This is fine when the cap set is curated centrally (a `carbon-capabilities` crate); it's annoying if a plugin author wants to define a custom capability for their own plugin. Custom caps would need a registry with stable ids, or a fallback to string-keyed for plugin-private caps. We'd probably do the former.
- The bitset has a fixed-size implication: if we have 1024 cap-ids, that's a 128-byte bitset per realm. With per-window scoping at v2 and 50 windows, that's 6.4 KB of bitsets. Negligible, but worth noting.
- Errors at the cap layer have to map id back to name for human-readable messages. The codegen emits a `CAP_NAMES: &[&str]` table for this purpose; lookup is `CAP_NAMES[cap_id as usize]`. One indirection in the slow error path.

**What comparable projects do:**
- **Capsicum (FreeBSD)**: per-fd rights as a u64 bitmask. Each `cap_rights_t` is a fixed-size structure; rights are integer constants. Same shape.
- **seL4**: capabilities as kernel objects, accessed by integer slot index. Formally verified.
- **Fuchsia / Zircon**: object handles as the only kernel ABI; integer u32 handles, no syscall takes a string. The model is exactly this.
- **Tauri 2**: still string-keyed per-command dispatch. We'd be going further than Tauri here, deliberately, because Tauri's call rate doesn't make it bite.
- **VS Code's command system**: string-keyed. VS Code's call rate from a single command palette is low; it doesn't matter.
- **Browser internals (Blink/Mojo)**: integer-keyed message ordinals after a string-to-int translation at handshake. Same compromise.

**Effort to ship:** Medium. ~2 weeks for the per-realm cap table with bitset and authority vec, ~1 week for the codegen integration, ~1 week for the error-message machinery. Total ~4 weeks, mostly because the integration with the codegen has to be airtight.

## Option B: string-keyed hashmap (status quo, refined)

Stay with string-keyed dispatch, refine the data structures: a `HashMap<&'static str, Authority>` with interned strings (so the key comparison is pointer equality after the first lookup), and a `HashSet<&'static str>` for the granted set. The cap check is `granted.contains(cap_name) && authorities.get(cap_name).check(...)`.

With interning, the cost drops from ~60 ns to ~30 ns. With lock-free hashmap (`dashmap` or similar) the contended-cost is similar. Without interning, it's ~60 ns plus allocator churn for the candidate string.

**What it buys:**
- Zero migration cost. The current code is already string-keyed; we'd just refine the data structures slightly.
- Custom capabilities from plugin authors are trivial — any string is a valid cap name; no registry needed.
- Error messages are free; the cap name *is* the human-readable identifier.
- Compatible with how Tauri 2 works, which means migration tooling for "from Tauri" is straightforward.
- No fixed-size implications. Cap names can grow without bound.

**What it costs:**
- 30–60 ns per call, vs 1–2 ns for the integer-indexed option. At 200k calls/sec on a busy frame, that's 6–12 ms/sec of overhead, which is 1% of total budget. Not catastrophic, but visible.
- Capability sprawl is unchecked. Plugin authors invent cap strings ad hoc; the global set grows; the lockfile has dozens of `clipboard-thing-12` entries that nobody reviews. This is exactly the doc-warned anti-pattern from `bad practises/07§2`.
- No structural protection against typo-squatting. `clipbaord.read` (typo) is a different cap from `clipboard.read`; nothing tells you it's wrong until runtime "permission denied."
- Per-window scoping at v2 means a `HashMap` per window, which is fine but has more allocator overhead than a bitset.

**What comparable projects do:**
- **Tauri 2**: this. Their cap-by-string model works because their call rate is low and their developer pool is large enough that the ergonomic win of "any string is a cap" matters more than the perf cost.
- **Electron's contextBridge**: string-keyed. Electron's threat model is "everything in main is trusted" so the cap layer is more cosmetic than enforcement.
- **VS Code's contributes points**: string-keyed. Same reasoning.

**Effort to ship:** Tiny. The current code is already this. Refining to interned strings is ~3 days; per-realm tables are ~1 week; the rest is already there. Total ~2 weeks.

## Option C: hybrid — integer-indexed for built-ins, string-keyed for plugin-private

Built-in capabilities (`fs.*`, `net.*`, `clipboard.*`, etc., the curated `carbon-capabilities` crate) are integer-indexed with the bitset gate. Plugin-private capabilities (a single plugin's `myplugin.foo`) fall back to string-keyed in a per-plugin hashmap, never crossing into the host's curated id space.

**What it buys:**
- The hot path (built-in caps, which are 90% of cap checks in a typical app — `fs.*`, `clipboard`, `net.http`) is integer-indexed and fast.
- Plugin authors keep the ergonomic benefit of "any string is a cap" for their own plugin's internals.
- The integer space is small and curated (a few hundred cap-ids), so the bitset stays tiny.
- Per-realm scoping is mostly bitset-based (cheap), with a small per-plugin hashmap for plugin-private caps (negligible).

**What it costs:**
- Two code paths in the dispatcher. The complexity tax of "is this a curated cap or a plugin-private cap" lives in the cap-check code forever.
- Plugin-private caps don't get the security-sprawl protection. A plugin author can still invent `myplugin.do-everything` and the host can't reject it because it's plugin-private.
- The interning rules need to be clear: where does `myplugin.foo` get interned? Per plugin? Globally? The simplest answer is "per plugin, in a `Vec<&'static str>` owned by the plugin's manifest", but that has subtle lifetime implications.
- The "is this curated or private" check is itself a runtime cost on every call. Probably only a few ns, but not zero.

**What comparable projects do:**
- **Linux capabilities (file caps)**: there's a curated set in `<linux/capability.h>` (about 40 caps); there's no plugin-private equivalent. Not exactly a hybrid.
- **Android permissions**: curated list in the framework, plus app-defined permissions in `<permission>` manifest entries. Apps can declare their own perms; system perms get faster-path checks. This is the closest analogue.
- **Tauri 2**: the `core:*` namespace is curated; everything else is plugin-defined. Tauri's check is uniform (string-keyed for both); they don't get the perf split.

**Effort to ship:** High. ~2 weeks for the curated integer-indexed path (same as Option A's bitset work), ~1 week for the plugin-private string-keyed fallback, ~2 weeks for the codegen integration that has to handle both paths cleanly, ~1 week for the dispatch-shape decision in the macro. Total ~6 weeks.

## The per-call HMAC question (and why it's a trap)

The source material in `features/security/06-ipc-protocol-security.md` proposes that every IPC frame, after a Noise IK handshake, carries a Poly1305 authentication tag computed over the frame contents and a session-derived key. The argument is that this defeats the threat of "an attacker who can write to the IPC pipe forges a frame from another realm." That argument is sound *if* the IPC pipe crosses a process boundary — exactly the mojo / WireGuard / Lightning model the source doc is drawing from.

It is wrong if the IPC is in-process. In-process, both ends of the "pipe" are in the same address space; an attacker who can write to the in-process IPC channel already has arbitrary memory access and HMAC over a frame they control with a key they can read is not an obstacle. Per-call HMAC for in-process is pure cost with zero benefit. The cost is:

- Poly1305 is around 50 ns per frame on AES-NI / NEON hardware. 200k calls/sec × 50 ns = 10 ms/sec, which is 1% of total CPU budget.
- The session-key derivation has to be done per realm, on every realm boot, with key zeroization on tear-down. That's hundreds of microseconds per realm boot, plus the secrets-handling discipline overhead.
- The frame format grows by 16 bytes (the tag) and 8 bytes (the nonce), every frame. At 1 KB average frame size that's 2.4% size overhead.
- The MAC verification adds a second decode pass over the frame, doubling the parse cost.

Each of these is small individually. Cumulative, they make the in-process IPC noticeably slower than the bare host-call cost, which is the perf line we're protecting. And we get *nothing* in return because the threat model is wrong: in-process, the attacker who can write to the IPC pipe has won regardless.

For *cross-process* IPC (subprocess plugins in v1.x, WASM plugins in v2), per-frame HMAC plus the Noise handshake is correct and we'll do it then. For in-process IPC (v1's primary mode, v2's primary mode for trusted plugins), it's a category error.

This needs to be a guardrail not just a decision: **per-call HMAC is rejected for in-process IPC, full stop**. The integer-indexed cap table (Option A) makes the per-call overhead 2 ns; the HMAC path would make it 100+ ns. We are not paying 50× per-call overhead for theatre.

## Comparison table

| Dimension | A: integer-indexed handle table | B: string-keyed hashmap (current) | C: hybrid |
|---|---|---|---|
| Per-call cost (excl. scope check) | ~2 ns | ~30–60 ns | ~5 ns hot, ~30–60 ns plugin-private |
| Capability sprawl protection | structural (curated id space) | none | partial (curated yes; private no) |
| Typo protection | structural (compile-time const) | none | partial |
| Plugin-private caps | needs registry | trivial | trivial for private; curated for built-ins |
| Per-realm table size | small bitset (128 bytes for 1024 caps) | hashmap (varies, 1–4 KB) | bitset + small hashmap |
| Migration from current | 4 weeks | 2 weeks | 6 weeks |
| Effort total | medium | small | high |
| Risk of getting it wrong | low (well-studied pattern) | very low (we already have it) | medium (two code paths) |
| Per-window scoping at v2 | free (per-realm bitset) | per-realm hashmap | mixed |
| Compatibility with HMAC trap | rejects HMAC unambiguously | rejects HMAC unambiguously | rejects HMAC unambiguously |

## Prior-art summary

- **Want to match seL4 / Capsicum / Fuchsia**: Option A. Small curated integer-cap world.
- **Want to match Tauri**: Option B. String-keyed everywhere; pay the 30 ns and move on.
- **Want to match Android**: Option C. Curated system perms + app-defined custom perms.
- **None of the comparison projects do per-call HMAC over in-process IPC.** The closest is browser-internal mojo, which is cross-process; for in-process they don't bother.

## What the question really is

Stripping away the noise, the question is: **how strongly do you want capability sprawl protection at the language level, and how much call-site rate do you expect to support without paying perf?**

If the answer is "I want sprawl protection and I expect 200k+ calls/sec on a busy frame": Option A. Cleanest end-state, a one-time migration.

If the answer is "I'm willing to live with a global namespace of cap strings and 30-60 ns per call is fine, our call rate is low": Option B. Cheapest, ship-tomorrow.

If the answer is "I want fast hot-path for curated caps and ergonomic plugin-private caps": Option C. Most engineering, most flexibility.

The triage and Bet 1 (perf differentiator vs Tauri/Electron) point toward Option A. Bet 4 (capability codegen as the security differentiator) is structurally easier with Option A because the codegen interns cap-ids at compile time and the surface is naturally closed. The risk in Option A is that we annoy plugin authors who want to define `myplugin.foo` casually — but the same authors will be glad we caught the typo `myplugin.fooo` at compile time, so the trade is probably fine.

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **Option A**. The per-call cost (1–2 ns) is structurally better than B (30–60 ns) by an order of magnitude and the perf differentiator vs Tauri/Electron is real once we get to 200k+ cap checks per frame. The sprawl protection and typo protection are non-trivial side benefits. The cost — a curated cap-id space requiring PR review for new caps — is the same kind of friction that has worked well for other curated APIs (Linux syscall numbers, HTTP status codes, X.509 OIDs).

Option C is tempting because it lets plugin authors keep the ergonomic ad-hoc cap UX. I'd reject it because the dual-path complexity isn't worth it for v1. If plugin authors really need plugin-private caps later, we can add them by extending the cap-id space and routing through the registry.

Option B is what you'd pick if migration risk dominates everything else. Given that we already plan a codegen rewrite of the plugin command surface, the migration risk for A vs B is small (the macro changes shape; the rest doesn't).

Per-call HMAC for in-process IPC: unambiguously rejected, regardless of A/B/C. Codify as guardrail.

## Open sub-questions, downstream of this

Whatever option you pick, these need answers next:

1. **Cap-id allocation policy.** If A or C: who owns the `carbon-capabilities` crate? How does a new cap-id PR get reviewed and merged? Probably the security-WG model (a small group of maintainers with explicit responsibility), but the policy needs to be written.
2. **Plugin-private caps in A.** If we go pure-A, how does `myplugin.foo` work? Probably it doesn't — plugin-private caps just aren't a thing in v1, and plugin authors who want them get told "use a built-in capability that fits, or propose a new built-in." That's a real ergonomic loss; worth being explicit about.
3. **Bitset size.** Picking 1024 cap-ids fits into 128 bytes and that's a sensible v1 number. But it's a number, and we should pick it deliberately rather than letting it grow to whatever's convenient. Probably 256 for v1 (32 bytes per realm), expandable to 1024 in a minor.
4. **Cap-id versioning across releases.** Once a cap-id is assigned, can it ever be reused? Almost certainly not (same constraint as ABI struct fields). The cap-id space is append-only, with deprecated ids reserved forever.
5. **What's the dispatch shape for inter-plugin RPC (`rpc.call: targets=[plugin::cmd]`)?** This adds a second integer-id space (the target id) plus the cap-id, and the check is "do I hold `rpc.call` AND is the target in the scope's allowed-target list?" Two integer lookups, both bitsets. Cheap. But the design needs to be specified.

These can wait until you've picked A, B, or C.
