# Choice: what does a Carbon plugin export?

This is the most upstream decision in the plugin epic. Every other choice — permissions, hot reload, signing, versioning, distribution — assumes a particular shape for the contract between the host and the plugin's compiled `.dll`/`.so`/`.dylib`. The shape isn't a refactor you can defer; it's something a plugin author binds against the moment they `cargo build`, and the moment a third party has done that, changing it has costs we don't currently pay.

This document lays out three options for that shape, what each one buys, what each one costs, what comparable projects have done, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences across the rest of this epic — into permission-model.md (which assumes a particular `Capabilities` slice shape on the host v-table), into hot-reload.md (which depends on whether persistence is a v-table slot or a separate symbol), into versioning-policy.md (which depends on whether forward compat is gated by a struct field or by symbol presence).

## What a plugin's "exported surface" actually is

Before we evaluate options, get clear on what we're choosing between. When the host loads a plugin with `dlopen`/`LoadLibraryW`, three things have to happen:

1. The host has to discover what the plugin offers — what commands it serves, what events it emits, what lifecycle hooks it implements, whether it cares about per-frame callbacks.
2. The host has to give the plugin a way to call back into the host — to log, to register handles, to emit events, to invoke other plugins.
3. The host has to negotiate compatibility — does this plugin's expected ABI match what the host can offer, and if not, fail cleanly before the plugin starts doing anything irreversible.

The choice in this file is *how those three things are wired*. There are essentially three shapes. The first is what carbon-native has today. The second is what `carbon-ideas/SDK/docs/01-plugin-abi.md` proposes. The third is the bridging shape that lets us migrate from one to the other.

## What carbon-native has today

The current loader in `runtimes/mini/src/plugin_loader.rs` looks for several named symbols per plugin:

- `carbon_plugin_register` — required, called once at load. The plugin returns its name, version, and capability requests.
- `carbon_plugin_before_paint` — optional, called on every frame before paint.
- `carbon_plugin_after_paint` — optional, called on every frame after paint.
- `carbon_plugin_handle_event` — optional, called for input events the host wants to forward.
- `carbon_plugin_command_<name>` — for each command the plugin exposes, a separately exported symbol the host `dlsym`s on demand when JS invokes it.

The host calls `dlsym` for each known hook name; if the symbol exists, that hook is wired; if not, the host gates with a null-check at every call site.

This works. Four reference plugins are built against it. It's also the design the source material in `carbon-ideas/SDK/docs/01-plugin-abi.md§7-8` and the triage in `_archive/00-triage-synthesis.md§2.16` both flag as wrong long-term — for a reason worth understanding before we evaluate the alternatives.

The wrong-ness has nothing to do with the per-symbol design *as it stands*. The wrong-ness is what happens when carbon-native v0.6 wants to add a new lifecycle hook — say, `carbon_plugin_on_low_memory` for the OS giving us memory pressure events. Under the per-symbol shape, every existing plugin that doesn't know about `on_low_memory` simply doesn't export the symbol; the host's `dlsym` returns null; the host gates with a null-check and skips. So far fine. Now the host wants to add `on_idle`. Same pattern. Now `on_suspend`. Now `on_resume`. Now `on_theme_change`. After three or four of these, the host's call sites are a pyramid of null-checks, and the plugin's exported-symbol table is a list with holes for every hook the plugin doesn't fill. Adding a new hook is *technically* forward-compat, but the host accumulates a maintenance burden and the plugin's symbol surface grows in a way the linker has to carefully manage to keep stripped on release builds.

It's exactly the failure mode `struct_size`-gated v-tables exist to avoid. Which is why option B is on the table.

## Option A: keep the per-hook symbols, harden them in place

Status quo, but with discipline. Each new hook is added as a new optional symbol. The host gates with null-checks. The plugin author exports only what they implement. Add CI to keep the symbol surface minimal. Add a `carbon plugin check` lint that warns on plugins with stale or misspelled hook names.

**What it buys:**
- Zero migration cost. The four current plugins keep working unchanged.
- Each hook is independently versionable in a sense — you can add `on_low_memory` without touching anything else.
- Symbols are easy to inspect with `nm`/`dumpbin` for debugging.
- No struct layout to commit to; we never have to say "field 7 of `CarbonHostV1` is `runtime_spawn`" and live with that forever.

**What it costs:**
- Symbol-table growth across the ecosystem. Each new hook is another `dlsym` lookup at load (cheap individually, costly in aggregate as the kernel and plugins age).
- The host's call-site pyramid: every per-frame, per-event, per-lifecycle path checks "is this symbol present?" and gates. After a year the call sites are noisy.
- The plugin author has to know which symbol names exist *as their hosting framework adds them*. Documentation drift becomes a real failure mode.
- The path to a single `carbon_plugin_entry` returning v-tables — which is where every modern dynamic-loader design has converged — gets harder, not easier, because every minor adds new ecosystem touch points.
- Forward compat through *removing* hooks (deprecating an obsolete one) requires every plugin author to do something. Under a v-table shape, deprecation is "this slot is unused now, the host calls a noop"; under per-hook symbols, the symbol is either present or not, and the host has to keep gating until every plugin has rebuilt.
- When a future host wants to know "what does this plugin do without calling it" — for capability auditing, marketplace listing, devtools introspection — there's no cheap way to enumerate. You'd have to `dlsym` every symbol you might care about. With a v-table, the host reads one struct.

**What comparable projects do:**
Per-hook exports were the norm in the 1990s. Apache `mod_*` modules, Nginx modules, classic Photoshop plugins — they all started this way. Modern dynamic plugin systems (LV2 audio plugins, VST3, Wasmtime components, COM, Mojo, Chromium PPAPI as it stood) have all converged on a single entry point that hands back a typed function table, gated by a size or version field. The historical reasons are exactly the maintenance ones above.

**Effort to evolve from today:** zero. It already works. The cost is paid by every minor release for the rest of carbon-native's life.

## Option B: a single `carbon_plugin_entry` symbol returning v-tables

Every plugin exports exactly one symbol:

```c
int32_t carbon_plugin_entry(const CarbonHostV1 *host, CarbonPluginV1 *plugin_out);
```

The host calls it once at load, passing in a struct of host-side function pointers (`emit`, `invoke`, `handle_register`, `log`, `metric_*`, the runtime handle, the granted capability slice, the config, identity strings). The plugin fills in another struct: its lifecycle callbacks (`on_ready`, `on_suspend`, `on_resume`, `on_unload`, `persist_save`, `persist_load`), its commands table, its event declarations, and a `userdata` pointer the host threads back into every callback.

Both structs lead with `abi_version` and `struct_size`. Forward compatibility is gated by `struct_size`: the host fills its struct with `sizeof(CarbonHostV1)` at compile time; an older plugin compiled against a smaller struct simply never reads the trailing fields. New fields are *only* appended; existing fields never move. The plugin similarly tells the host how big its struct is so the host knows how many slots it can read. This is exactly the shape `carbon-ideas/SDK/docs/01-plugin-abi.md§3-4` defines.

The full ABI surface looks roughly like this (paraphrased from the SDK doc):

```c
typedef struct CarbonHostV1 {
    uint32_t abi_version;
    uint32_t struct_size;

    const char *plugin_name;
    const char *host_version;

    const CarbonCapability *permissions;
    uintptr_t                permissions_len;

    CarbonValue config;            // MessagePack-shaped tagged union

    void *runtime;
    int32_t (*runtime_spawn)(void *runtime, CarbonTask task);

    int32_t (*emit)(void *host, CarbonEvent ev);
    int32_t (*invoke)(void *host, CarbonInvoke inv);

    CarbonHandleId (*handle_register)(void *host, CarbonHandleVTable *vt, void *obj);
    int32_t        (*handle_release)(void *host, CarbonHandleId id);

    void (*log)(void *host, CarbonLogRecord rec);
    void (*metric_counter)(void *host, const char *name, int64_t delta);
    void (*metric_gauge)(void *host, const char *name, double value);
    void (*metric_histogram)(void *host, const char *name, double sample);

    void *host_ctx;
} CarbonHostV1;
```

And the plugin side:

```c
typedef struct CarbonPluginV1 {
    uint32_t abi_version;
    uint32_t struct_size;
    void    *userdata;

    int32_t (*on_ready)   (void *ud);
    int32_t (*on_suspend) (void *ud);
    int32_t (*on_resume)  (void *ud);
    void    (*on_unload)  (void *ud);

    int32_t (*persist_save) (void *ud, CarbonByteBuf *out);
    int32_t (*persist_load) (void *ud, CarbonBytes data);

    const CarbonCommandEntry *commands;
    uintptr_t                 commands_len;

    const CarbonEventDecl *events;
    uintptr_t              events_len;

    CarbonInitError init_error;
} CarbonPluginV1;
```

**What it buys:**
- One symbol. The plugin's exported-symbol table is a single name; everything else is hidden visibility. Symbol-surface walking (loader-hardening.md) is a one-line check: "is the only `STB_GLOBAL` `STT_FUNC` symbol named `carbon_plugin_entry`?"
- Forward compatibility comes for free. The host adds a new field (`on_theme_change`, `metric_summary`, whatever), bumps `struct_size`, and old plugins compiled against the smaller struct don't notice. New plugins compiled against the larger struct check `host->struct_size` before reading the new field.
- The host can introspect the plugin without calling it. It reads `commands` and `events` arrays from `plugin_out` and knows everything the plugin offers. This is the foundation for `carbon plugin info`, devtools panel listings, and the static-file marketplace index in marketplace-shape.md.
- Capability negotiation is structured. The host fills `permissions` with the granted set before calling `entry`; the plugin's `entry` reads it and either initialises with the available capabilities or returns `CarbonInitError::PermissionDenied` cleanly.
- The migration path to a future `CarbonHostV2` (when something actually has to break, which we hope is years away) is well-defined: ship a `CarbonHostV2` struct alongside `CarbonHostV1`; old plugins keep getting v1; new plugins get v2; one minor of overlap.
- It matches what `carbon-ideas/SDK/docs/01-plugin-abi.md` already documents in detail. The SDK design in `carbon-ideas/` was written assuming this shape. Picking it makes the SDK doc the canonical reference; picking option A would invalidate large parts of it.

**What it costs:**
- Migration of the four current reference plugins. Each one has to rewrite its top-level wiring against the new entry point. The actual command and event implementations don't change; only the registration plumbing. Estimate: 2–3 days per plugin, mostly in the SDK macro work.
- The Rust SDK has to provide a `#[carbon_plugin]` macro that emits `carbon_plugin_entry` plus the v-table fill. This is straightforward but has to be written and tested.
- Once shipped, the v-table layout is *frozen*. Inserting a new field in the middle is a breaking change forever. We have to be disciplined about appending only.
- A struct-size-based design has a subtle failure mode: if the host advertises `struct_size = 200` but the plugin was compiled assuming the struct is 256 bytes (because it was built against a newer SDK), the plugin must check before reading the trailing fields. SDKs make this safe with a generated check, but it's a foot-gun if someone writes a plugin in raw C without the SDK.
- The "all eggs in one basket" property: a typo in the v-table fill (forgetting to set a field, swapping two fields by mistake) is a memory-corruption bug that crashes the host at first call. The SDK macros catch this in Rust, but for tier-2 languages writing against `carbon_sdk.h` directly, it's a real risk.

**What comparable projects do:**
- **COM** (Microsoft, since 1993): one entry point per DLL (`DllGetClassObject`), returns interface pointers. Each interface has a stable v-table; new functionality lives behind new interfaces (`IFoo2`, `IFoo3`). The cost of COM's discipline is API sprawl; the benefit is genuine forward compat across decades.
- **Wasmtime components**: a `.wasm` file declares its imports/exports through a structured interface. Forward compat is via the component model's type system; the host reads what the component needs and what it provides without invoking arbitrary code first. Same shape, different machinery.
- **LV2 audio plugins** (open standard): one `lv2_descriptor()` symbol returns a struct of function pointers per plugin instance type. The struct has a version field; new fields are appended.
- **VST3** (Steinberg): single `GetPluginFactory()` entry point returning factory interfaces. v-table-based. Same shape.
- **Apache modules** (`mod_*`): a single `module` static-extern symbol that points to a struct of hook function pointers. Same shape since Apache 2.0 in 2002.

There is no modern dynamic plugin system that uses per-hook exported symbols as its forward-compat strategy. The pattern was abandoned for the same reasons we'd abandon it.

**Effort to ship from current state:** medium. About 3 weeks per `_archive/00-triage-synthesis.md§5.C PLG-1`. Breaks into:
- Define `CarbonHostV1` and `CarbonPluginV1` in a versioned header (`packages/carbon-sdk/include/carbon_plugin.h`). 2 days.
- Write the Rust SDK macro `#[carbon_plugin]` that emits both the entry point and the v-table fill. 4 days.
- Migrate the four reference plugins to use the new macro. 2 days each, parallelisable.
- Update the host loader to call `carbon_plugin_entry` and read the v-tables. 3 days.
- Integration test: load a plugin built against an older `struct_size` and confirm it still runs. 2 days.

## Option C: ship both, deprecate per-hook over one minor

The bridging shape. Add `carbon_plugin_entry` as a *new optional* symbol; the host prefers it; falls back to the per-hook symbols when not present. After one minor (say v0.5 → v0.6), warn on plugins that don't export the new symbol; after a second minor (v0.6 → v0.7), refuse to load them.

The migration window is what `_archive/00-triage-synthesis.md§2.16` proposes and what `carbon-ideas/SDK/docs/07-versioning.md§2` calls "the SDK requires the shim for at least one minor host version after a major ABI bump."

**What it buys:**
- The four current reference plugins keep working unchanged through v0.5 → v0.6. The migration is on a schedule; nobody has to migrate on the critical path of "ship v0.5."
- For the brief window when both shapes are in production, plugins built against either shape work. This matters once we have external authors — even before v1.0, the early-adopter plugin authors have a non-flag-day migration path.
- It's the disciplined-deprecation pattern that every long-lived C library uses. `glibc` does it for syscalls; `libcurl` does it for option enums. It's a known good pattern.

**What it costs:**
- The host carries both code paths until the per-hook fallback is removed. That's 100–200 lines of loader code that exists for one minor and then dies. Not free, but bounded.
- The Rust SDK's macro emits both for the migration window — a v-table fill *and* a set of per-hook exports — so plugins built with the new SDK work on both old and new hosts. After the per-hook fallback is removed, the macro stops emitting per-hook symbols.
- There's a temptation to leave the dual-emit in place "just in case." Hold the line: once v0.7 is out, the per-hook shape is dead.
- Documentation and tooling has to explain *both* shapes briefly during the migration window, then prune the older shape's docs aggressively when the window closes.

**What comparable projects do:**
- This is the path Tauri took from v1 to v2 for plugins. Tauri 1's plugin trait was Rust-only and tightly coupled; Tauri 2 introduced a more decoupled shape with capabilities. The migration window was rough — about a year of "Tauri 1 plugin works, Tauri 2 plugin works, you can't use both in the same app" friction — but the eventual outcome was the right shape. The lesson: keep the migration window short and noisy. Don't let it become "Tauri 1 still works, why bother migrating?" for years.
- **glibc**'s symbol versioning is the more rigorous version of this for C libraries: every symbol carries a version tag, old binaries link to old versions, new binaries link to new versions, both coexist in the same `.so` indefinitely. We don't need that level of mechanism — Carbon's plugin ecosystem will be small for years — but the discipline is the same.

**Effort to ship from current state:** medium-plus. About 4 weeks: the option-B work plus the dual-emit logic in the SDK macro plus the host's fallback path plus the phase-out timeline.

## What you're actually picking between

The question isn't really "A vs B vs C" because A is a non-starter once you accept that the host will keep adding lifecycle hooks (which it will). The real question is **B or C — do we hard-cut at one release, or do we run a one-minor migration window?**

If you go B (hard cut at v0.5):
- All four reference plugins migrate before v0.5 ships. They're all in the same repo, so this is coordinated.
- No external plugin authors exist yet, so no third-party breakage.
- The host code stays clean. One ABI shape from day one.
- The ABI surface gets exercised earlier, which means design mistakes surface earlier. Worth real money.

If you go C (one-minor window v0.5 → v0.6):
- The four reference plugins migrate in parallel with v0.5 development; they don't have to be done before v0.5 ships.
- Any external plugin authors who started early (proof-of-concepts, internal tools) get a friendly migration path instead of a hard break.
- The host carries dual-load logic for one minor. Disposable code, but real code.
- The ABI surface is exercised on both shapes briefly, which is more testing surface for a benefit (third-party migration grace) we may not actually need at this stage.

There's a meta-consideration. We're pre-v1; nobody outside the project has shipped a Carbon plugin yet. The "third-party migration grace" benefit of option C is mostly hypothetical until v0.5 actually exposes the ABI to external authors. If the answer to "do we have external plugin authors today?" is no, the case for C weakens substantially — the migration window protects nobody who exists.

The case for C still applies if the answer to "will we have external authors soon?" is yes — i.e., if v0.5 is the release that opens the gate to external plugins. In that case, paying for the migration window is paying for the credibility of "we don't break plugins randomly," which is the same thing as bet 5 in the load-bearing bets.

## Comparison table

| Dimension | A: per-hook (status quo) | B: single entry, hard cut | C: dual emit, one-minor migration |
|---|---|---|---|
| Effort from today | 0 | ~3 weeks | ~4 weeks |
| Symbol-surface complexity | grows with each new hook | always one symbol | one symbol after migration; 5–10 during |
| Forward compat strategy | symbol presence + null-check | `struct_size` field | `struct_size` plus dual-emit during window |
| Host loader code | per-hook gates; grows over time | reads two structs | dual path for one minor, then collapses |
| Host introspection (info, devtools) | requires calling each hook | reads structs without calling | reads structs after migration |
| External-plugin breakage risk | none (yet); high after first new hook | high if any external plugins exist at v0.5 | low; bounded by the window |
| Match with SDK docs in `carbon-ideas/` | contradicts the docs | matches the docs | matches the docs after migration |
| Migration discipline required | none | flag-day | window-policed (must remove fallback on schedule) |
| Risk profile | low short-term, growing long-term | medium one-time | low |

## Prior art summary by precedent

- **Want to match COM, VST3, LV2, Apache modules, modern dynamic plugin systems generally**: option B or C.
- **Want to match early-2000s "we just add new exported symbols" plugin systems** (no modern example I'd point to): option A.
- **Want to match Tauri's v1→v2 migration discipline**: option C (with a hard schedule for removing the fallback).
- **Want to match glibc-style indefinite coexistence**: not on offer here. We don't have the symbol-versioning mechanism, and we shouldn't build it for a pre-v1 plugin system.

## What about a hybrid where some hooks remain symbols?

A reasonable variant of option B: keep `carbon_plugin_entry` for everything *except* per-frame paint hooks, which stay as separate symbols (`carbon_plugin_before_paint`, `_after_paint`) so the host can `dlsym` them once at load and call them with no v-table indirection on the hot path.

This is overthinking. A v-table dispatch is one indirect call. Modern CPUs predict it perfectly after the first invocation. The cost is a couple of cycles, well below measurement noise on a 7 ms frame budget. Mixing two shapes for one hot-path optimization isn't worth the complexity.

If profiling ever shows v-table dispatch as a frame-budget problem (it won't), the right answer is to cache the function pointer in the host's per-plugin state and call it directly — same effect as a separate symbol, no ABI complication.

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **option C, with v0.5 → v0.6 as the migration window and the per-hook fallback hard-removed in v0.7.**

The reasoning: the cost of the migration window (a few hundred lines of disposable host code, a slightly more complex SDK macro for one minor) is small. The benefit is real even if external authors haven't shown up yet — the discipline of "we run a migration window even when we technically don't need to" is exactly the muscle we want in place before bet 5 (stable ABI past v1) starts cashing checks. Practising the migration discipline once on the path to v1 makes the post-v1 commitment credible.

Option B is the cleaner end-state if you're confident there are no external plugin authors at v0.5 and you don't mind the optics of "we hard-broke our four reference plugins on the same day." It saves a week. It's defensible.

Option A is the only one that's wrong on the merits — it's path-of-least-resistance now in exchange for compounding cost forever, which is exactly the trade we should never take.

## Open sub-questions

Whatever you pick, these need answers downstream:

1. **What's the canonical header name?** `carbon_plugin.h`? `carbon_sdk.h`? Where does it live in the repo (`packages/carbon-sdk/include/`?), and is it the same file the Rust SDK consumes via `bindgen` or a hand-written `extern "C"` block?
2. **Is `CarbonValue` (the MessagePack-shaped tagged union for config and event payloads) defined in this header, or in a separate `carbon_value.h` shared with the wire-format code?** The cleanest split is "ABI types here, wire types elsewhere," but the tagged union shape leaks across.
3. **What's the freeze policy for `CarbonInitError`?** New error codes are forward-compat-friendly (old plugins return only the codes they know about), but renaming an existing one breaks API consumers. Do we promise the enum is append-only, or do we let it churn pre-v1?
4. **How is the v-table fill verified at compile time in Rust?** The macro can emit `const _: () = assert!(size_of::<CarbonPluginV1>() == ...);` to catch struct-layout drift between the SDK and the kernel. Worth deciding now whether the SDK ships these checks or whether we trust both sides to recompile against the same header.
5. **Do per-command function pointers live in the v-table or in a separate command-table struct?** The SDK doc puts them in `CarbonCommandEntry` arrays, which is the right answer (commands are dynamic; the v-table is static). But the boundary deserves to be explicit.

These can wait until you've picked B or C. Tell me which, and I'll write the consequences across permission-model.md, hot-reload.md, versioning-policy.md, and the SDK doc index.
