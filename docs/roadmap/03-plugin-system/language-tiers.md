# Choice: which languages get a Carbon plugin SDK?

A Carbon plugin is, at the OS level, a `.dll`/`.so`/`.dylib` exporting one symbol that the host calls into. Anything that compiles to a shared library and can write a single C-ABI function can be a plugin. That's the floor.

The ceiling is a different question. A *first-class SDK* is more than the floor — it's a maintained language binding crate, a `carbon plugin create --use-<lang>` template, scaffolding macros that hide the v-table boilerplate, type-generation that turns `plugin.toml` into native types, documentation written in the language's idioms, and a test harness that runs `cargo test` / `zig build test` against a mock host. Each language we promise that to is roughly one engineer-month upfront and one engineer-week per quarter ongoing, indefinitely.

This document is about which languages are worth that bill at v1.0, which can wait, which sit at "tier-2 community" status (the C ABI is documented; we won't stop you), and which we politely decline.

The cross-language scaffolds in `carbon-ideas/_extracted/` show the scope honestly. Each scaffold is a complete plugin in a different language: Rust, Zig, C++, C#, Go, TypeScript. Reading them side by side makes clear what changes per language and what stays constant — which in turn tells you what the SDK has to maintain per language. **It does not pre-decide.** Once you've picked tiers, I'll write the consequences into the CLI command surface (which `--use-<lang>` flags exist), the build pipeline (what toolchains we need to detect in `carbon doctor`), and the docs site (which language gets prominent featuring vs which gets a wiki page).

## What the floor and ceiling look like in detail

The floor — what any language with a working C-ABI cdylib can do — is described in `abi-design.md`. The plugin author writes:

```c
int32_t carbon_plugin_entry(const CarbonHostV1 *host, CarbonPluginV1 *plugin_out);
```

…fills in the v-tables, and they have a plugin. They don't get the `#[carbon_plugin]` macro. They don't get type-checked command dispatch. They get documentation in `carbon_sdk.h` and they're on their own. This is fine for a determined plugin author; it's brutal for a casual one.

The ceiling — a first-class SDK — adds:

1. **Language-native plugin scaffold** that hides the v-table fill. In Rust, `#[carbon_plugin]` on a struct, `#[command]` on functions, `#[entry]` on the init function. In Zig, comptime validators that walk an `extensions` namespace. In each case, the plugin author writes idiomatic code in their language and the SDK lowers it.
2. **Type generation** from `plugin.toml`. Commands declared in TOML get typed argument and return shapes in the plugin's source language, *and* in the TS that calls them. Drift between the manifest and the source becomes a compile error.
3. **Capability tokens** that compile-check permission usage. In Rust, the `FsRead` token has no public constructor; without it, `read_file` is unreachable.
4. **A mock host harness** so plugin tests don't need a running engine.
5. **Documentation in the language's idioms.** Rust docs use `serde`, `tokio`, `async fn`. Zig docs use `comptime`, `errdefer`, `Allocator`. C# docs use Roslyn-generated registries and `[Attribute]`-based decoration. They're not the same document with names changed.

Each of those five is a real and persistent engineering bill. The triage in `_archive/00-triage-synthesis.md§1.1 SUB-1.1` (LOAD-2) names this directly: "Single-language plugin SDK at v1.0 (Rust); Zig as v1.1 if demand or if Zig is already in carbon-native's toolchain. Drop C# (NativeAOT 5–15 MB minimum per plugin = 3–10× the kernel itself), drop Go (runtime conflict on Linux when two Go-built `.so`s load in one process). The 'TypeScript plugin' concept is a category error."

We'll re-derive each of those calls below from the scaffolds and the source material, instead of taking them at face value.

## What the scaffolds in `carbon-ideas/_extracted/` actually show

The six scaffolds are written by someone who believed all six languages should be peers. Reading them side by side is informative because the divergences tell you where the SDK's per-language cost actually lives.

**Rust** (`my-plugin-scaffold/my-plugin/`): the canonical reference. `inventory`-style link-time registration, `#[nova::plugin]` and `#[nova::extension]` macros, derive-driven serialization via `serde`. The folder name is the plugin id (read at compile time via `env!("CARGO_PKG_NAME")`); rename the folder, rename the plugin.

**Zig** (`my-plugin-zig/`): comptime reflection instead of macros. `nova.declarePlugin(Plugin, extensions)` walks an `extensions` namespace at compile time, runs comptime validators, builds vtables. No `inventory` crate equivalent — Zig's `@import` graph is the discovery mechanism. The folder name is read by `build.zig` and asserted to match `build.zig.zon`'s `.name`. Async via `nova.Task(T)` (Zig's stackless coroutines).

**C++** (`my-plugin-cpp/`): CMake derives the plugin id from the folder via `get_filename_component`, emits a `nova_plugin_id.h` header. Static-init pattern via custom linker section to survive dead-stripping. `nova::Task<T>` coroutines (C++20). libclang walks translation units to harvest commands for codegen.

**C#** (`my-plugin-csharp/`): csproj filename = plugin id. Roslyn source generators (`Nova.SourceGen` analyzer) emit a registration table and a `[ModuleInitializer]`. `[NovaExtension(typeof(Plugin))]` attribute scopes extension classes. Built on .NET 8; uses C# 12 syntax (collection expressions, primary constructors, target-typed `new()`).

**Go** (`my-plugin-go/`): structural interfaces with marker methods (`NovaCommandsMarker()` to prevent accidental satisfaction). Registration via `init()` functions in side-effect-imported subpackages. `go generate` writes a `pluginid_generated.go` with the kebab-case id (since Go identifiers can't contain hyphens). Codegen via `go/ast` and `go/types`.

**TypeScript** (`my-plugin-ts/`): TC39 stage-3 decorators (`@plugin`, `@command`, `@event`). Decorator side-effects fire on module load. `package.json#name` = plugin id, asserted at prebuild. Same registration discipline as the other languages, executed by ESM module evaluation order.

The scaffolds tell a consistent story at the *surface*: every language has the same extension points, the same TOML/YAML/csproj-style manifest, the same registration discipline, the same threading model (renderer thread for paint, runtime threads for everything else). What differs is the *machinery* per language: macros vs comptime vs static-init vs Roslyn vs `init()` vs decorators.

That uniformity is exactly the property that lets carbon-native pick languages à la carte without committing to all six. Each first-class SDK is independent. Adding Zig later doesn't cost anything in the Rust SDK; dropping Go doesn't break anything else.

## What "TypeScript plugin" actually means and why it's a category error

The TS scaffold in `carbon-ideas/_extracted/ts-and-go/my-plugin-ts/` looks like a peer to the Rust scaffold. It is not. The text of `carbon-ideas/SDK/ARCHITECTURE.md§1` is explicit: *"Native plugins are the only code that ships per-app outside of TS."* The whole point of the plugin system is to call OS APIs the JS engine doesn't ship. A "TypeScript plugin" is just code in your bundle.

The TS scaffold's architecture doc tries to handwave around this:

> *"The host runtime is itself TypeScript on the engine's V8/QuickJS-like runtime, so TS plugins live in the same address space and the same runtime as the host."*

This is wrong on two counts. First, carbon-native's host runtime is *Rust*, not TypeScript — the JS engine (QuickJS) is embedded in the Rust binary, not the other way around. Second, there is no "host TS bundle" for plugins to share an address space with; the app's JS bundle and the plugin would be separate JS realms even if they were both in JS.

What people actually mean when they propose "TS plugins":

- **An npm package the app imports.** Already supported. It's just code. Not a plugin in any architectural sense; lives in the app's `.qbc.zst` bundle.
- **A worker that the host spins up.** Already exists per `carbon-ideas/SDK/docs/09-threading-model.md` — `nova.offload(fn)`. Not a plugin; a JS thread.
- **A way to write extensions without compiling Rust or Zig.** This is the request hiding behind the others, and it's a reasonable one — but the answer is *not* "TS plugins as a peer of Rust plugins." The answer is "JS plugins as a tier-3 thing in v2, running in a worker, with capability checks at the host," per `carbon-ideas/production/v2/03-plugin-model.md§3.2`. That's a different shape entirely from the cross-language scaffolds.

So: **TypeScript plugin is not a tier we offer.** Anything someone is trying to build via "TS plugin" is either (a) JS in the app bundle (no SDK needed), (b) a worker (existing API), or (c) a v2-or-later JS-in-worker tier that's still not what the cross-language scaffolds proposed.

Drop it from the matrix. The five real candidates are Rust, Zig, C/C++, C#, and Go.

## Option A: Rust only at v1.0

The conservative pick. Ship a polished Rust SDK; document the C ABI in `carbon_sdk.h` for tier-2 authors who want to use C, C++, Zig, or anything else; come back to first-class non-Rust SDKs after v1.0 ships and we know what real plugin authors actually need.

**What it buys:**
- One SDK to maintain. The engineering team's whole attention on getting the Rust surface right.
- The macro work, type-generation, mock-host harness, capability-token machinery — all of these exist exactly once, in Rust, polished, documented, and tested.
- Plugin authors who don't already use Rust can either learn it (rite of passage; not unreasonable for native plugin work) or use the C ABI directly (uncomfortable but possible).
- The decision can be revised later. Adding Zig at v1.1 is incremental; we won't have committed to anything that blocks it.

**What it costs:**
- Plugin authors who would write a Carbon plugin in Zig today, but won't write one in Rust, don't show up to the ecosystem at v1.0.
- The "carbon-native is for Rust people" perception. Tauri shipped Rust-only for years and that perception calcified.
- The cross-language scaffolds in `carbon-ideas/_extracted/` represent real design work that goes unused; if we tell their author "we only ship Rust at v1," that work has to be re-evaluated as v1.1+ scope or thrown away.

**What comparable projects do:**
- **Tauri**: Rust-only plugins through v1; v2 added the same shape we're considering here (one C-ABI entry point, theoretical multi-language support, in practice everyone still writes Rust). The Tauri lesson is that "Rust-only at the SDK level" is the de-facto outcome even when the ABI is technically multi-language.
- **Bun**: plugins are JS or written via `napi-rs`. Different shape entirely.
- **Deno**: extensions are Rust + WebIDL bindings. Rust-only at the extension level.

**Effort to ship from current state:** small-medium. Most of the Rust SDK work is already in motion — `carbon-plugin` crate exists in skeletal form, `#[command]` and `#[entry]` macros are sketched in `carbon-ideas/SDK/`. Polishing to v1.0 quality is roughly 4–6 weeks of work.

## Option B: Rust at v1.0, Zig at v1.1

The triage in `_archive/00-triage-synthesis.md§1.1` recommendation. Rust gets the polished SDK at v1.0; Zig gets the same thing one minor later, after we've validated the Rust SDK shape against real plugin authors.

The Zig SDK is small enough to ship as a real second tier rather than as "tier-2 community-supported." The scaffold in `carbon-ideas/_extracted/cpp-zig-csharp/my-plugin-zig/` is realistic: comptime validators do most of the work that Rust macros do; the SDK package is a few hundred lines; the test harness is straightforward. There's no language runtime to fight with — Zig produces clean cdylib output, no GC, no allocator surprises.

There's also a strategic argument: if we end up using `zig cc` as the cross-compilation toolchain (per `09-distribution-and-updater/cross-compilation.md`), Zig is already in carbon-native's developer dependency surface. Adding Zig as a first-class plugin language doesn't add a new toolchain to install; it adds an SDK on top of one we'd require anyway.

**What it buys:**
- A real second-language story without the cost of two SDKs at v1.0. The Rust SDK ships first, gets exercised, and the Zig SDK ports the lessons.
- Lower-friction path for plugin authors who prefer Zig's footprint and comptime story over Rust's borrow checker.
- Reinforces the "the C ABI is real and multiple languages are first-class against it" claim, which is the marketing-friendly version of bet 5.
- Modest engineering bill: about 4–6 weeks for the Zig SDK once the Rust SDK has stabilised.

**What it costs:**
- We commit to maintaining two SDKs in parallel from v1.1 onward. About 1 engineer-week per quarter of ongoing maintenance per SDK, plus duplicated docs work.
- Zig is pre-1.0. Major language changes between Zig releases are real (the async story has been rewritten twice; the build system is mid-refactor). Pinning a Zig version means committing to one for years; tracking new versions means re-validating the SDK on every Zig release.
- The Zig contributor pool is small. "We accept Zig SDK contributions" is generous in principle; in practice the maintenance burden falls on whoever volunteers, and there may not be a volunteer.

**What comparable projects do:**
- **Bun**: written in Zig + C, but plugins are JS/napi-rs. They didn't ship a Zig plugin SDK and they're the largest Zig-using project in production.
- **TigerBeetle**: written in Zig; doesn't have plugins.
- **Roc**: Zig compiler; doesn't have a plugin model.

There is no precedent for "Zig as a first-class plugin SDK alongside another language." We'd be writing the playbook.

**Effort to ship from current state:** medium. The Zig SDK is about 4–6 weeks once the Rust SDK is stable. Plus ongoing maintenance.

## Option C: Rust + Zig + C/C++ at v1.0

Add C and C++ as documented tier-2 paths at v1.0 (no scaffolding, no macros, just a maintained `carbon_sdk.h` + examples). Treat tier-2 as "we won't stop you, we won't break the C ABI, we'll review PRs to the example, but we won't write per-language ergonomics for you."

The C++ scaffold in `carbon-ideas/_extracted/cpp-zig-csharp/my-plugin-cpp/` is reasonable — CMake-derived plugin id, libclang for codegen — but the *scope* of a polished C++ SDK is large (coroutine machinery, libclang integration in our build pipeline, CMake module to find the SDK, the whole `nova plugin scan` libclang adapter). That's first-class scope, not tier-2 scope.

**What tier-2 looks like in practice:**
- `carbon_sdk.h` is the documented contract. We commit to its shape per `versioning-policy.md`.
- An `examples/cpp-plugin/` and `examples/c-plugin/` directory with a working plugin built against the C ABI. CI builds them on every commit so we notice when we break them.
- Documentation pages explaining the v-table fill, the v-table read, panic safety, and the threading model.
- No macros, no template generator (`carbon plugin create --use-cpp` simply doesn't exist), no IDE integration, no codegen from `plugin.toml`. The author writes everything by hand.

**What it buys:**
- C/C++ plugin authors can ship plugins on day one. There are non-trivially many C/C++ programmers who'd consider a Carbon plugin if the path exists, and zero if it doesn't.
- "We document the C ABI seriously" is a credibility signal for bet 5 that costs us very little — the documentation has to exist anyway for tier-1 SDK authors.
- We avoid the bait of a polished C++ SDK that Rust SDK authors don't want to maintain.

**What it costs:**
- A trickle of "the C example doesn't compile on Windows" / "the C++ example needs a newer libstdc++" support requests, indefinitely. Bounded but real.
- The temptation to upgrade tier-2 to tier-1 is constant. Saying no consistently is its own discipline.

**What comparable projects do:**
- **Apache modules**: C is the canonical SDK; everything else is community. Documented C ABI + working examples. This is the pattern.
- **VST3**: documented C++ ABI with first-class C++ SDK; community wrappers in everything from Rust to JUCE. Differs from us because they ship the C++ SDK as first-class rather than tier-2.
- **PostgreSQL extensions**: documented C ABI; no first-class non-C SDK. Community wrappers exist but are a wild west.

**Effort to ship from current state:** small additional cost on top of option B. About 2 weeks of effort: write a C++ example, write a C example, set up CI to build them per platform, document the contract.

## What about C#?

The triage rejected C# explicitly. The reason is binary size: NativeAOT for a hello-world produces a 5–15 MB executable; for anything with reflection or runtime libraries pulled in, it's 20+ MB. A 20 MB plugin is 13× the kernel. Even one such plugin in an app blows the deployed-app size story we're trying to maintain.

There's also a less-discussed problem in the C# scaffold (`carbon-ideas/_extracted/cpp-zig-csharp/my-plugin-csharp/`): it relies on `[ModuleInitializer]` and Roslyn source generators. Both work, but they assume the .NET runtime is loaded into the host process. If we statically AOT-link the .NET runtime into every C# plugin's `.dll`, we pay the binary-size cost per plugin. If we make the host load a shared .NET runtime, we've added a 30–50 MB host-side dependency that contradicts the kernel-budget story entirely.

There's no version of C# plugins that fits the size budget. **Drop entirely.** Document this in the FAQ so people stop proposing it.

## What about Go?

The triage rejected Go too, for a different reason: the Go runtime conflict on Linux. When you build two Go cdylibs and load them in the same process via `dlopen`, you get *two Go runtimes* in the same address space. They each register signal handlers; they each manage their own GC; they each try to own SIGURG for goroutine preemption. The result on Linux is a process that crashes randomly under load. This isn't a Go bug — it's the architectural reality of Go's runtime model when forced into the cdylib world.

The Go scaffold in `carbon-ideas/_extracted/ts-and-go/my-plugin-go/` doesn't acknowledge this. Its threading section says: *"Inside an extension method, you can `go ...` freely."* What it doesn't say is *"…unless another Go plugin is loaded in the same process, in which case which Go scheduler picks up the goroutine is undefined."*

There's also the binary-size problem (Go cdylibs are 2–6 MB minimum because the runtime is statically linked). Less catastrophic than C# but still real.

**Drop entirely.** Go is not a plugin language for a host-process model. If someone needs to call a Go library from a Carbon plugin, the right answer is "wrap the Go library in a subprocess and shell out via stdio" — which is a tier-3 thing in `sandboxing-tiers.md`, not a tier-1 SDK.

## The full matrix

| Language | Tier proposal | Reason |
|---|---|---|
| Rust | First-class at v1.0 | The reference SDK; everything else is tier-2 from this perspective. |
| Zig | First-class at v1.1 | Small SDK to write; aligns with cross-compilation toolchain story; Zig pre-1.0 churn is the main risk. |
| C++ | Tier-2 (documented C ABI + example) at v1.0 | Real C++ plugin authors exist; first-class is overscope; tier-2 is achievable. |
| C | Tier-2 (documented C ABI + example) at v1.0 | The literal target of the C ABI; barely costs anything beyond C++. |
| C# | Drop | Binary-size budget incompatible (NativeAOT 5–15 MB minimum, runtime conflicts). |
| Go | Drop | Runtime-conflict-on-Linux when two Go cdylibs load; binary size; signal-handler ownership. |
| TypeScript | Drop (category error) | Not a plugin in the architectural sense; "TS plugin" = code in the app bundle. v2 may add a JS-in-worker tier that's not this. |

## Comparison of options

| Dimension | A: Rust only | B: Rust + Zig (v1.1) | C: Rust + Zig + C/C++ tier-2 |
|---|---|---|---|
| v1.0 SDK count | 1 | 1 | 1 (Rust) + 1 tier-2 (C/C++ shared) |
| Engineering bill upfront | 4–6 weeks | 4–6 weeks | 6–8 weeks |
| Engineering bill ongoing | 1 week/quarter | 2 weeks/quarter (after v1.1) | 2 weeks/quarter + tier-2 examples upkeep |
| Plugin author audience | Rust devs | Rust + Zig devs | Rust + Zig + C/C++ devs |
| Marketing posture | "Rust-first" | "Rust-and-Zig, C ABI documented" | "Real multi-language plugins, four supported tiers" |
| Risk | Slow ecosystem if Rust-only proves narrow | Zig pre-1.0 churn | Modest support burden for tier-2 |
| Alignment with cross-compilation story | neutral | reinforces (Zig already needed) | reinforces |

## What you're actually picking between

The real question is **how confident are you that v1.0's plugin ecosystem can be Rust-only and still feel credible?**

If yes (Rust is enough, we add Zig later): option A. Lowest cost, lowest risk, narrowest near-term audience.

If no (we need at least the *option* of non-Rust plugins to be marketable): option C. Tier-2 C/C++ + first-class Rust at v1.0, Zig at v1.1. Highest near-term audience, slightly higher engineering bill.

Option B (Rust at v1.0, Zig at v1.1, no tier-2 C/C++) is the in-between. It costs less than C, but it leaves "we don't even document the C ABI as a first-class thing" sitting in the FAQ. Given the C ABI documentation has to exist anyway for the Zig SDK to work against it, the marginal cost of upgrading to "documented + an example you can copy" is small. So B mostly only makes sense if you're confident no C/C++ plugin author will arrive in the v1.0 timeframe.

The deeper question is about marketing, not engineering. "Carbon-native ships first-class plugin support for Rust" is true under all three options. "Carbon-native is multi-language" is true under B and C; it's not under A. The credibility of the multi-language claim is part of bet 5 (the plugin ABI is stable, plugin authors can target it from any language) — and that bet's whole point is "the marketplace fills with diverse plugins." If the marketplace at v1.0 has 4 first-party Rust plugins and nothing else, the bet hasn't started cashing.

## Prior-art summary by precedent

- **Want to match Tauri** (formally multi-language; in practice Rust-only): option A, with the documentation gesture toward C ABI being just a gesture.
- **Want to match VST3** (one canonical SDK, C ABI documented, community fills in the rest): option C.
- **Want to match Apache modules** (C is the SDK, everything else is community): would be option B if Rust were swapped for C. As stated: not on the table.
- **Want to match PostgreSQL extensions**: similar to Apache. C is the SDK; community handles the rest. Not what we'd do.
- **Want to match Bun's plugin model**: plugins are JS or napi-rs. Different architecture; not applicable.

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **option C, with Rust as the polished first-class SDK at v1.0, Zig as first-class at v1.1, and tier-2 C/C++ documented from v1.0 onward.** Drop C#, drop Go, drop TypeScript-as-plugin from the conversation entirely.

The reasoning: C is the literal target of the ABI; refusing to ship a C example is a posture, not a real saving. C++ adds maybe two days more (write the example, point at CMake docs). Zig at v1.1 is the right tradeoff between credibility and engineering bandwidth — we don't have to ship two SDKs at v1.0, but we commit publicly to Zig being on the roadmap, which keeps the cross-language posture honest.

The drops are easy. C# and Go don't fit the binary-size or runtime-coexistence story; explaining why in the FAQ is more useful than relitigating it. TypeScript plugins as a peer of Rust plugins is a category error; the v2 JS-in-worker tier (if it ever lands) is a different conversation.

Option A is defensible if you're confident the v1.0 ecosystem can grow purely from Rust. It's not wrong; it's just narrower. If we ship A and discover six months in that the Zig and C/C++ holdouts represent half the would-be plugin authors, we're behind on tier expansion. If we ship C and discover nobody writes plugins in C/C++, we've spent two extra weeks on examples that didn't pay off — which is the cheaper failure.

But the call is yours. Tell me your pick and I'll wire it into the CLI's `--use-<lang>` surface, the doctor checks, the docs landing page, and the marketplace's per-language filter.

## Open sub-questions

Whatever you pick, these need answers downstream:

1. **What's the minimum Rust version (MSRV) for the Rust SDK?** Older stable means broader compatibility; newer stable means we get to use 2024-edition features. Picking too old is more painful than picking too new.
2. **For tier-2 C/C++**, do we ship a single `carbon_sdk.h` header that's ABI-stable, or do we expose the SDK as a build-time C library that users link against? Header-only is simpler; library-based gives us more freedom to add helpers.
3. **For Zig at v1.1**, which Zig version do we commit to (0.13? 0.14? master)? Pinning is necessary; the question is what version makes the SDK shippable for the longest time before we have to upgrade.
4. **Do we offer a `carbon plugin create --use-c` or `--use-cpp`?** If yes, those become first-class-shaped expectations even though the SDK is tier-2. Probably no — keep the create flag as the visible mark of first-class status.
5. **What does the "TS plugin?" FAQ entry actually say?** It needs to redirect to "you probably want either an npm package, a worker, or to wait for v2's JS-in-worker plugin tier" without being condescending about it.

These can wait until you've picked tiers.
