# Keep-doors-open rules: what v1 must avoid even if we never ship mobile

This is the most pragmatic file in this folder. It is also the one whose conclusions affect v1 work directly, regardless of which way the scope question goes. If you're in a hurry and only want to read one file in this epic, this should be the one.

The thesis: there is a small set of architectural decisions that v1 will make in the normal course of building the desktop product. Some of them have a *desktop-shaped* answer and a *portable* answer that costs almost the same. Others have a desktop-shaped answer that's slightly cheaper than the portable answer, but where the portable answer doesn't hurt anything if mobile never happens. And a few have answers that are cheaper for desktop *only* by foreclosing mobile entirely — and those are the dangerous ones, because the cost of reversing them later is high and the cost of avoiding them in v1 is low.

The rules below are about that third category. They cost almost nothing to follow in v1, and they cost a lot to retrofit in v3 if we change our mind. **Following them is sound engineering hygiene whether or not we ever go mobile.**

## Why this file isn't a "mobile prep" file

A common pattern in cross-platform frameworks is for the desktop team to write documents like "here's how we're getting ready for mobile" — abstractions, indirection layers, multi-platform plumbing — that turn out, when mobile work actually starts, to have been wrong. The actual mobile work invariably has to revisit those abstractions because the desktop team didn't know enough about mobile constraints to design good abstractions for them.

This file does the opposite. It is *not* about pre-building mobile infrastructure. It is about a small number of *commitments not to foreclose options*. The difference is important: foreclosure prevention costs near-zero in v1; speculative infrastructure costs real engineering time and is usually wrong.

The rules below are framed as "don't do X" rather than "build Y." They're guardrails, not deliverables.

## Rule 1: the JS↔Rust boundary is serializable

The kernel-to-JS boundary today passes a mix of things. Some are simple data — strings, numbers, booleans, arrays of those. Some are more complex — objects with shape known at compile time. Some are *opaque host references*: a JS value that holds a `Box<T>` or a `Rc<RefCell<T>>` on the Rust side, exposed to JS as an opaque handle that JS can pass back to Rust to reach the underlying T.

The first two categories are serializable: they can be encoded as MessagePack (or JSON, or Bincode, or whatever wire format you pick) and reconstituted on the other side without losing meaning. The third category is *not* serializable: a `Box<T>` is a specific memory address in a specific process; it has no meaning outside the process that owns it.

The rule: **the JS↔Rust boundary should be serializable in principle.** Concretely, this means:

- Every type that crosses the boundary should have a Serde-shaped representation, even if today's implementation passes a pointer for performance.
- Opaque handles should be id-based, not pointer-based. The Rust side keeps a `HashMap<HandleId, Box<T>>`; the JS side gets a numeric `HandleId`. The id is meaningful; the underlying pointer is not.
- The kernel should never expose a JS value that *cannot* be serialised, even if no current code path actually serializes it.

Why this matters for mobile: on iOS specifically, and on any future WASM target, the JS↔Rust boundary may end up crossing a more rigid divide than "pointer in the same process." It might cross a process boundary (subprocess plugin tier, a future possibility). It might cross a serialised boundary if the JS engine and the renderer end up in different lifecycle scopes (background JS being suspended while the renderer keeps drawing, say). It might cross a network boundary if v3.3-shape distributed plugins ever happen. Any of those use cases breaks if the boundary contains pointers.

Why this matters for v1 anyway: it makes the kernel testable headlessly without the JS engine running. It makes hot reload simpler (handles can be re-registered with the same id post-reload; pointers can't). It makes time-travel devtools possible later. It makes plugin sandboxing tiers cleaner. And — most importantly for current work — it forces a clarity about what counts as "framework state" versus "runtime artifact" that the codebase benefits from regardless of mobile.

Cost in v1: small. Today the kernel mostly already follows this rule; the deviations are in a handful of places where a pointer leaks across the boundary for ergonomic reasons. Cleaning them up is a one-week task and produces a nicer surface.

Cost of not following it: when mobile happens, every place the rule is violated is a forced refactor at exactly the worst time, when the team is also dealing with platform plumbing.

## Rule 2: no `repr(Rust)` types cross FFI

This is the C-ABI version of Rule 1. The plugin loader passes types between the kernel and plugin DLLs. Some of those types are standard C-ABI shapes (`*const c_char`, `usize`, `extern "C" fn`). Some are Rust-shape types (`String`, `Vec<u8>`, `&str`, `Arc<T>`).

Rust-shape types have a layout the Rust compiler is allowed to change between versions. If kernel built with Rust 1.85 passes an `Arc<T>` to a plugin built with Rust 1.86, and 1.86 changed `Arc`'s internal layout, the plugin reads garbage. This is the *exact* reason Rust does not have a stable ABI; all C-shape FFI must use C-shape types.

The rule: **no `repr(Rust)` type ever crosses the plugin FFI boundary, even if the kernel and the plugin happen to be built with the same compiler version today.** Concretely:

- All FFI function signatures use `extern "C"` and pass C-shape types only: pointers, lengths, integers, function pointers, opaque structs with fixed C layout.
- Where strings need to cross, use `*const u8 + usize` length pairs. Never `&str` or `String`.
- Where collections need to cross, use `*const T + usize` pairs or use the host-allocator helpers (`host_alloc`/`host_free`) defined in the plugin ABI. Never `Vec<T>`.
- Where smart pointers seem necessary, use opaque handles with explicit `acquire`/`release` C functions. Never `Arc` or `Rc` directly.

This is largely how the kernel already works (the plugin ABI was designed with this in mind). The risk is *drift*: a future PR adds a "convenience" function that takes `&str` because both sides happen to be Rust today. The rule needs to be enforced in code review, possibly in clippy, definitely in the plugin SDK template that third-party authors will use.

Why this matters for mobile: on iOS, plugins are statically linked, which means they're built as part of the same Rust workspace as the kernel and they *do* share a compiler version. The temptation will be to relax the no-`repr(Rust)` rule because "it's all one workspace anyway." That temptation should be resisted, because the moment we relax it on mobile, the desktop dynamic-loading path is the only place where the rule still matters and the friction will grow until somebody proposes harmonising by relaxing desktop too.

Why this matters for v1 anyway: forward compat across Rust versions, plugin authors who use a different Rust version than we do, and the general principle that "C-ABI surfaces should be C-shaped" is just correct.

Cost in v1: zero, basically. The rule is already in place; this file is a commitment to keep it in place.

Cost of not following it: a future Rust upgrade silently corrupts plugin-loaded data, with the corruption only manifesting under specific allocation patterns. This is the worst kind of bug to debug and the rule exists to prevent it.

## Rule 3: the FrameClock abstraction is not Win32-bound

The renderer's frame loop is driven by a clock. On Windows, the natural clock is `QueryPerformanceCounter` paired with `DwmFlush` (vsync alignment via the desktop window manager). On macOS, it's `CADisplayLink`. On Linux/X11, it's whatever the compositor provides, which varies. On Linux/Wayland, it's `wl_surface.frame` callbacks. On iOS, it's `CADisplayLink`. On Android, it's `Choreographer`. On WASM, it's `requestAnimationFrame`.

Every one of these is a different API. The kernel already has to handle three of them (the desktop trio). The risk is that the abstraction layer over them is shaped wrong — for instance, if the kernel pulls timing data from `QueryPerformanceCounter` directly in renderer code and the abstraction is "we have a Windows clock and a Linux clock and a macOS clock," then porting to mobile means inventing two more clocks and refactoring all the call sites.

The rule: **render-loop timing is mediated by a `FrameClock` trait (or equivalent) whose interface is platform-agnostic.** Concretely:

- The trait's methods should return abstract concepts: "the next frame will display at time T," "the current frame's vsync deadline is T+16ms," "the device prefers 60 Hz / 120 Hz / variable."
- The trait should not expose Win32 handles, `CADisplayLink` pointers, or any platform primitive.
- Renderer code should depend only on the trait, not on any concrete impl.
- Concrete impls live in a `platform/` module with one file per OS.

This is how `tao` (the windowing crate carbon-native uses) already works for window management. The frame-clock abstraction is similar in shape and should be similar in structure.

Why this matters for mobile: porting the renderer to iOS means writing a `CADisplayLinkFrameClock` impl. If the trait is already there, this is a one-week task. If the trait isn't there and renderer code reaches into `QueryPerformanceCounter` directly, this is a multi-week refactor of the renderer that will introduce bugs.

Why this matters for v1 anyway: testing. A `MockFrameClock` impl lets the renderer be tested deterministically — "advance the clock by 16ms, run a frame, assert the output." This is invaluable for snapshot testing, performance regression testing, and devtools time-travel. The mobile use case is a side benefit; the test use case is the immediate justification.

Cost in v1: medium. The abstraction probably exists in some form already, but it's worth auditing once and making sure no platform-specific timing primitives leak into renderer code. Maybe one engineering week to clean up.

Cost of not following it: every mobile port involves rewriting parts of the render loop, and every test that uses real timing is flaky.

## Rule 4: dynamic plugin loading is one strategy among several, not the only strategy

The plugin model today is "plugins are dynamic libraries loaded with `dlopen`/`LoadLibraryExW`." This is the default and it works on every desktop OS. It is also illegal on iOS, where dynamic libraries outside the app bundle cannot be loaded at runtime.

There is a temptation to design the plugin system around the assumption that dynamic loading is always available: the plugin lifecycle has `dlopen` semantics baked in, the plugin ABI assumes the loader is `dlopen`, the hot-reload story assumes the plugin's symbol table can be re-resolved at runtime, etc. Some of those assumptions are fine even on a static-linking platform; some of them are not.

The rule: **the plugin system treats "static linking at build time" as a valid way to load a plugin, equivalent in semantics to dynamic loading at runtime.** Concretely:

- The plugin entry point is a function (`carbon_plugin_entry`) regardless of whether it's reached via `dlopen` symbol lookup or static linking + a registry call. Both ways produce a function pointer.
- The build pipeline can produce two artifact shapes for a plugin: a `.dylib`/`.dll`/`.so` for dynamic loading, *or* a `.rlib`/`.a` for static linking. Both compile from the same source.
- The plugin's ABI version handshake works the same way in both cases. The static-linked case happens at compile time (mismatched versions don't link); the dynamic-linked case happens at load time. The handshake protocol is the same.
- The hot-reload story is dynamic-only. That's fine; static-linked builds don't have hot reload, by definition. But the rest of the plugin lifecycle should work without hot reload, so static-linked builds aren't second-class.

This is closer to how Bevy plugins work (static linking is the default; dynamic loading is opt-in for development) than to how Tauri plugins work (dynamic loading is the default and static linking is an afterthought).

Why this matters for mobile: it's the difference between "we can ship to iOS in a quarter" and "we can ship to iOS after a six-month plugin model rewrite." If the rule is followed in v1, the mobile plugin work is mostly "switch the build to produce static `.a` files instead of dynamic `.dylib` files." If it isn't followed, the mobile plugin work is "redesign the plugin model."

Why this matters for v1 anyway: dev-time builds are faster when plugins can be statically linked (no `dlopen` overhead, smaller binary if LTO can cross the plugin boundary, simpler debugging). Production builds where the developer wants a single self-contained binary work better with static linking. Embedding carbon-native into a host process where dynamic loading is awkward (a CI tool, an IDE plugin) needs static linking. None of these are mobile use cases; they're desktop use cases that benefit from the same flexibility.

Cost in v1: small to medium. The plugin SDK already supports producing both shapes for some plugins; making it uniform across all plugins is mostly Cargo workspace shaping and ABI test coverage. Maybe two engineering weeks.

Cost of not following it: see "redesign the plugin model" above.

## Rule 5: capabilities don't assume `dlopen`-style loading

Related to Rule 4 but distinct. The capability system today is: a plugin declares its capabilities in `plugin.toml`; the lockfile aggregates them; the host enforces them at call time. The flow assumes the plugin is loaded dynamically at runtime, which is when the capability check happens.

On a static-linked build, all capabilities are known at compile time, because all plugins are known at compile time. The capability check can happen earlier (or differently): at link time, at app-startup time, or at first-call time. The semantic should be the same — "this plugin has this capability or it doesn't" — but the *temporal* shape can be different.

The rule: **the capability enforcement model is independent of when the plugin was loaded.** Concretely:

- Capability checks happen at call sites, not at load sites. "Did the plugin call into `fs.read`?" is the question; "did the plugin's `.so` declare `fs.read` at `dlopen` time?" is *not* the question.
- The lockfile is consulted whenever a capability is invoked. If the plugin was static-linked, the lockfile entries are still present (they just got generated at build time instead of plugin-add time).
- The capability codegen pipeline produces the same artifact regardless of whether the plugin is dynamic or static.

This is mostly already true today. The risk is, again, drift: a future change "optimises" capability checking by binding to the plugin's `dlopen` symbol table; suddenly the static-linked case stops working.

Why this matters for mobile: mobile has zero dynamic loading. If capability checks are tied to dynamic loading, capabilities don't work on mobile. That's catastrophic for the entire security/clarity story.

Why this matters for v1 anyway: it makes the capability system orthogonal to the plugin loader, which is good factoring. It also makes the capability system testable without a real plugin (a synthesized capability claim plus a synthesized call works fine).

Cost in v1: small. Mostly a code-review rule about not coupling the two systems.

Cost of not following it: the capability system has to be redesigned for mobile, which means it has to be redesigned, period.

## Rule 6: no `process::Command::spawn` in the kernel

The kernel has no business shelling out to other processes. Today this is true by accident — there's no obvious reason the kernel would need to. The rule is to keep it true on purpose.

The reason: on iOS, spawning subprocesses is forbidden for App Store apps. Sandboxes prevent it. Apple review rejects apps that try. On Android the situation is slightly looser but still constrained (you can spawn subprocesses but only with very limited environment, and battery/lifecycle ramifications make it risky).

If the kernel never spawns subprocesses, the kernel runs unchanged on mobile. If it does, every subprocess call is a porting blocker.

The rule: **the kernel does not spawn subprocesses. Plugins may, gated by capability (`shell.spawn`).** Concretely:

- The kernel's runtime contains no `std::process::Command` usage.
- The kernel's runtime contains no `tokio::process::Command` usage either, if tokio is in the kernel at all (separate question, see `02-binary-size-and-cold-start/tokio-investigation.md`).
- Subprocess work — spawning the system browser for OAuth, running an external tool, executing a build step — is a *plugin* responsibility. The plugin declares `shell.spawn` and runs the subprocess.
- The kernel exposes no API that wraps subprocess execution.

Why this matters for mobile: see above.

Why this matters for v1 anyway: subprocess spawning is the largest single source of capability creep. Once the kernel can spawn anything, the kernel can spawn anything, and the capability story is undermined. Keeping subprocess work plugin-side keeps the capability accounting honest.

Cost in v1: zero. The kernel doesn't spawn subprocesses today.

Cost of not following it: capability creep, plus a mobile porting blocker if mobile happens.

## Rule 7: file-system operations don't assume desktop file-system shape

Desktop file systems have predictable shapes: a root, user-writable home directories, system directories, executable PATH, configuration directories with platform conventions (`~/.config` on Linux, `~/Library/Application Support` on macOS, `%APPDATA%` on Windows). Code that assumes "I can write files anywhere I have permission" works.

Mobile file systems are *containerised*: each app has its own private sandbox, no access to other apps' files, no concept of "the user's documents folder" in the desktop sense (iOS has a user-visible Files surface but it's permission-mediated). Code that assumes desktop shape breaks.

The rule: **path access in the kernel goes through capability-gated APIs that are defined abstractly, not in terms of desktop file-system shape.** Concretely:

- "Read the app's bundled resources" is one capability (`fs.bundle.read`).
- "Read/write the app's private data directory" is another (`fs.private.read`, `fs.private.write`).
- "Access user-visible files" is another, gated by a user-permission prompt on mobile (`fs.user.pick`).
- "Access arbitrary paths the developer specifies" is *not* a kernel capability. It's only available through specific plugins that declare it explicitly, and the lockfile makes it visible.
- Path strings in the API surface are abstract — they refer to logical locations ("private data dir," "bundled resources dir") rather than absolute filesystem paths.

This is a bigger lift than the other rules because it shapes the entire file-access API. The kernel today has some path access; making it abstract is real work.

Why this matters for mobile: every file-system call has to map to a sandbox-shaped operation. If the API is already abstract, the mapping is trivial. If the API is "give me an absolute path," the mapping requires every call site to be rewritten.

Why this matters for v1 anyway: capabilities are more meaningful when they're scoped. `fs.read("/etc/passwd")` is a different statement than `fs.read.private(...)`, and the latter is much harder to misuse. The capability system in `04-security-and-capabilities/` benefits from this rule whether or not we ever ship mobile.

Cost in v1: medium. Probably a couple of weeks of API surface review and refactor.

Cost of not following it: a real porting blocker plus a weaker capability story.

## Rule 8: don't bake "windows are top-level OS resources" assumptions deep

Desktop apps own their windows: a window is a top-level OS resource, addressed by a handle, can be moved, resized, closed, raised, given a title, given an icon. Multi-window is the norm.

On mobile, "window" doesn't map: an iOS app has a single root view controller; an Android app has a single Activity stack. iPadOS has multi-window-shaped scenes that are loosely similar to desktop, but the API is `UIScene`, not `tao::Window`. Multi-window on mobile is the exception, not the norm.

The rule: **window operations are mediated by a `Surface` (or equivalent) abstraction, where a Surface is "a place pixels go," not "a desktop window."** Concretely:

- The renderer's input is a Surface, which has a size, a scale factor, and a frame clock.
- Window-shaped operations (set title, raise, close) live above the Surface abstraction in a `Window` impl that's desktop-only. Code that doesn't need them sees only Surface.
- The kernel supports multi-Surface, but doesn't assume each Surface corresponds to a desktop window.
- iOS UIScene maps to a Surface; Android Activity maps to a Surface; desktop tao::Window maps to a Surface (plus a Window-overlay).

This is largely how the rendering pipeline already works internally — the renderer doesn't care what kind of window is hosting it. The rule is to keep that boundary clean and not let "every renderer is a window" leak into framework or app code.

Why this matters for mobile: porting the renderer to iOS is "implement a UIScene-backed Surface." Porting the framework to mobile is "make sure no Char primitive assumes Window." If the Surface abstraction is clean, this is a few weeks. If not, it's a redesign.

Why this matters for v1 anyway: testing again. A `MemorySurface` for headless tests works the same way. The `OffscreenWindow` already in carbon-native is a Surface in disguise; making the abstraction explicit makes the test story cleaner.

Cost in v1: small. Mostly an audit.

Cost of not following it: framework code with Window assumptions has to be untangled when mobile happens.

## Summary table

| Rule | What it prevents | v1 cost | v3 cost if violated |
|---|---|---|---|
| 1. JS↔Rust serializable | non-serializable references in API | small | refactor every API site |
| 2. No `repr(Rust)` over FFI | layout corruption across compiler versions | zero (already followed) | catastrophic, hard to debug |
| 3. FrameClock abstracted | platform-clock leaks in renderer | small | renderer refactor |
| 4. Plugins support static linking | mobile plugin model rewrite | small to medium | plugin model rewrite |
| 5. Capabilities decoupled from `dlopen` | capability system bound to dynamic loading | small | capability system redesign |
| 6. No subprocess in kernel | subprocess spawning illegal on iOS | zero | cap creep + mobile blocker |
| 7. Abstract file-system API | desktop-FS-shape assumptions | medium | file-system API redesign |
| 8. Surface ≠ window | multi-window assumptions | small | framework redesign |

The cumulative cost in v1 is on the order of a few engineering weeks across the listed rules. The cumulative cost of *not* following them in v3 is on the order of multi-engineer-quarters of refactoring at exactly the wrong moment. The case for following them is strong even under Position A (never ship mobile), because most of them improve testability, capability hygiene, and architectural cleanliness regardless of platform.

## What this file is not

This file is *not* a list of "things to build for mobile readiness." It does not propose a `MobileEventLoop` trait or a `PlatformAdapter` indirection layer or any other speculative abstraction. Speculative abstractions designed without real second-platform pressure are usually wrong, and the cost of being wrong is more than the cost of doing nothing.

The rules above are about *constraints*: don't do the thing that locks us out. They're not about *constructions*: don't preemptively build the thing that the mobile port would need.

The construction work — actually building the mobile renderer, the mobile plugin loader, the mobile capability emitter — is in `if-we-ship-it.md`, and only happens if the scope question lands on B or C.

## Open sub-questions

These are smaller decisions downstream of the rules above. They affect v1 work and should be answered as part of normal v1 planning:

1. **Rule 4 — at what build level is "static linking" supported?** Cargo workspace flags? A CLI flag (`carbon build --static-plugins`)? A `carbon.toml` setting? The mechanism exists; it's the surfacing that's open.
2. **Rule 7 — what's the minimal set of file-system capabilities for v1?** `fs.bundle.read` + `fs.private.read` + `fs.private.write` is probably enough. But `fs.user.pick` (the file-picker dialog) on desktop is fundamentally different from `fs.user.pick` on mobile, and the capability needs to express the difference.
3. **Rule 8 — does the framework expose `Window` in app code, or is it always behind a higher-level component?** If apps write `<Window title="...">` directly, mobile breaks. If apps write `<App>` and the framework owns the window-shaped concerns, mobile is easier. This is a Char/framework-layer question that touches `08-framework-layer/`.
4. **Should there be a CI check that enforces these rules?** Rule 2 (no `repr(Rust)` over FFI) is mechanically checkable. Rule 6 (no `process::Command` in the kernel) is grep-able. Rule 4 (static linking works) could be a build matrix entry. The others are harder to mechanically check but reviewable in PRs.
5. **How do we communicate these rules to plugin authors?** The third-party plugin SDK docs need to explain that static linking is supported and the no-`repr(Rust)` rule applies. Not enforcing it on third parties means we won't be able to use their plugins if mobile happens.

These can be answered in normal v1 planning. None of them is blocked on the scope question; all of them benefit from being settled regardless of which way it goes.
