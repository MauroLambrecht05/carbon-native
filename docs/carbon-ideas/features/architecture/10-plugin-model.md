# 10 — Plugin Model

The plugin model defines the trust boundary between Carbon's host and third-party native code. Every choice here cascades into the security story, the IPC protocol, and the upgrade plane.

---

## D-090 — Plugin loading mechanism

**Decision.** How does a plugin's code reach the host?

**Options.**
- **C-ABI dylib** (current; `.so`/`.dll`/`.dylib` loaded with `dlopen`).
- **WASM Component Model** (sandboxed; portable; slower).
- **gRPC subprocess** (full process isolation; high latency).
- **All three** as tiers.

**Tradeoff matrix.**

| Option | Latency | Isolation | Portability | Language reach |
|---|---|---|---|---|
| C-ABI dylib | ++ (in-process call) | − | + | Rust, Zig, C, C++ |
| WASM | + (compiled) | ++ | ++ | growing |
| gRPC subprocess | −− | ++ | ++ | any |

**Deep dive.**

In-process dylib is the lowest-latency option: a plugin call is a function pointer dispatch, ~5 ns. The cost is no isolation — a plugin bug (memory corruption, infinite loop) can crash or corrupt the host.

WASM via wasmtime/wasmer is the right answer for untrusted code: real sandbox, real portability, capability-mediated host imports. The cost is ~2–10× slower than native (Wasmtime's Cranelift code is good but not at native parity), and the build story is different per language.

gRPC subprocess is full isolation but adds millisecond-level call latency, making it inappropriate for hot-path callbacks. It is the right choice for very long-running plugins (a media decoder, an LLM client) that interact only at coarse granularity.

The tiered model: trusted plugins (signed by Carbon team or first-party operator) load as dylibs; untrusted plugins load as WASM; specific plugins opt into subprocess for crash isolation. The plugin manifest declares its tier; the host enforces.

**Verdict.** **C-ABI dylib v1 (trusted); WASM tier added in v2 (untrusted); subprocess opt-in throughout.**

**Confidence.** High. **Rank.** ★★★★★

---

## D-091 — Manifest format

**Decision.** Plugin manifest serialization.

**Options.** TOML, JSON, YAML, custom binary.

**Deep dive.**

Plugin manifests are read at build time (capability collection) and at runtime (verification). They're human-edited.

- **TOML**: comments, sections, decent for nested data. Cargo uses it. Reads natively in Rust (`toml` crate).
- **JSON**: ubiquitous, but no comments, awkward for declarative data.
- **YAML**: human-friendly but parser pitfalls (the Norway problem, indentation bugs).
- **Custom binary**: not human-edited; pointless for manifests.

TOML is the right call. Cargo, Tauri, and most Rust projects converge on it; tooling already exists.

**Verdict.** **TOML.**

**Confidence.** High. **Rank.** ★★

---

## D-092 — Hot reload

**Decision.** Can plugins reload without restarting the host?

**Options.** No reload (restart only); dylib swap with state loss; dylib swap with state persistence (`Persist` trait).

**Deep dive.**

Restart-only is the simplest. Dylib swap with state loss is intermediate: the plugin reloads, but its in-memory state resets. State-preserving requires a serialization protocol — the plugin defines a `Persist` trait whose `serialize`/`deserialize` round-trips state across the swap.

The Persist trait isn't free: the plugin author must explicitly mark which state survives (network connections close, but cached data survives). The host orchestrates: quiesce, serialize, dlclose, dlopen, deserialize, resume.

Round trip: 30–80 ms for a typical plugin. App-restart cycle is 2–5 s. The win is huge for the developer iteration loop. For end users, hot-reload is rarely user-visible (plugin updates ship via the update channel).

**Verdict.** **State-preserving via `Persist` trait; opt-in per plugin.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-093 — Plugin language matrix

**Decision.** Which languages get first-class plugin SDKs?

**Options.** Rust only; Rust + Zig; Rust + Zig + C; Rust + Zig + C + Go (via cgo); broad.

**Deep dive.**

Every additional language is a maintained SDK: macros for entry points, scaffolding generator, type-generation from the plugin manifest, test harness, docs. The cost per language is ~1 engineer-month upfront and ~1 week/quarter ongoing.

Rust is the obvious first-class. Zig is a natural second: small runtime, easy C ABI, comptime metaprogramming for the entry-point boilerplate. C is third — necessary for wrapping legacy libraries, even if no one writes greenfield plugins in it.

C++ is doable via a thin Rust wrapper; first-class is overkill. Go via cgo brings the Go runtime and GC into the plugin process; not worth it. Swift, Kotlin: out of scope. Python: never (the GIL and runtime are too heavy).

**Verdict.** **Rust first-class, Zig first-class, C via shim, C++ via wrapper. Others later.**

**Confidence.** Medium. **Rank.** ★★★

---

## D-094 — Plugin event model

**Decision.** How do plugins receive events?

**Options.** Sync callback per event; async event stream; per-event opt-in registration.

**Deep dive.**

Sync callbacks are the simplest API but cap throughput on the slowest plugin. Async with correlation IDs allows the host to issue events without waiting and the plugin to reply at its own pace; backpressure is explicit.

The hybrid: events are dispatched async; replies are correlated via IDs that the framework manages; plugins that need synchronous semantics (render-time queries) get a typed sync channel that the host opts into.

**Verdict.** **Async by default with correlation IDs; sync channel opt-in for render-time.**

**Confidence.** High. **Rank.** ★★★

---

## D-095 — Inter-plugin communication

**Decision.** Can plugins talk to each other directly?

**Options.** Direct shared memory; via the host (broker); not at all.

**Deep dive.**

Direct sharing breaks the trust model: two plugins should not be able to bypass the host's capability checks by talking sideways. The principled answer is "via the host": plugins emit events, other plugins subscribe; the host mediates, audits, and enforces capabilities.

The cost is ~1–10 µs per plugin-to-plugin event vs ~100 ns for direct shared memory. For app-shell event rates (UI events, signal updates) this is negligible.

Direct shared memory is allowed only between cooperating plugins explicitly declared in the manifest, and only behind a capability — so the user sees and consents.

**Verdict.** **Through the host by default; opt-in shared memory with capability and consent.**

**Confidence.** High. **Rank.** ★★★

---

## D-096 — Plugin dev tooling

**Decision.** What ships in the `carbon` CLI for plugin authors?

**Options.** Bare scaffold; full toolkit (create/dev/test/publish); no tooling.

**Deep dive.**

A plugin author needs: scaffold (`create`), iteration loop (`dev` with hot reload), tests (`test` against a mock host), packaging (`build` to signed artefact). All four belong in the `carbon` CLI; ad-hoc Cargo invocations create friction and divergence.

The `carbon-plugin-test` mock host (mentioned in `SDK/README.md`) is the test runner's backbone: it lets `cargo test` exercise the plugin against a fake host without spinning up the real engine. This is what makes the plugin development loop quick.

**Verdict.** **Full `create/dev/test/publish` CLI; mock host as test backbone.**

**Confidence.** High. **Rank.** ★★
