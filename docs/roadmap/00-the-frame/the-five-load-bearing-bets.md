# The five load-bearing bets

These are the five things carbon-native is betting will be true. If any of them turns out to be wrong, the project's premise breaks and we should reconsider the rest of the roadmap. They should be revisited honestly before each major release.

This file isn't a list of decisions to make — those live in their own files. It's a list of *premises*. Decisions are downstream of these.

## Bet 1: A 1.5 MB native desktop framework is meaningfully better than a 5 MB one

The bet: there is a real, marketable difference between "carbon-native apps are 1.5 MB" and "carbon-native apps are 5 MB." Users notice. Developers notice. Reviewers notice. CI bandwidth notices. The download experience is faster. The "this can't be a real desktop app, it's too small" reaction is part of the marketing.

Why it might be wrong: the truth is most desktop apps people use are between 50 MB and 500 MB, and users don't pick apps based on download size. If you ask a typical user "would you rather have a 1.5 MB app or a 5 MB app, all else equal," they shrug. The size difference is an engineering aesthetic, not a user-facing feature.

Why we're betting on it anyway: because *all else is not equal*. A 1.5 MB binary loads faster, starts faster, takes less RAM, and forces architectural discipline. The discipline is what we're actually buying. If we relax the size budget, the kernel grows to absorb every "useful default" and we end up at Tauri's 8 MB or Slint's 5 MB, at which point we have no architectural differentiation. The size budget is a forcing function for the rest of the project's choices.

How we'd know we lost the bet: if at v1 we're shipping a 1.5 MB kernel but every real-world app pulls in five plugins that total 30 MB, the size story is undermined. The kernel size by itself is meaningless if the deployed-app size matches Tauri's. The mitigation is plugin discipline (`03-plugin-system/`) and avoiding the temptation to ship "default plugins" that everybody pulls in.

What revisiting looks like: at v1.0 ship, audit the size of `kitchen` and `counter-app` and the demo apps, including the plugins they actually use. If the median deployed app is over 10 MB, we lost the bet.

## Bet 2: CPU rasterization is fast enough for typical desktop UIs at 144 Hz

The bet: tiny-skia (CPU) plus our own paint scheduling can handle typical desktop UI workloads at 60 Hz comfortably and 144 Hz acceptably, on a 2020-era laptop. We do not need GPU rasterization for the kernel.

Why it might be wrong: complex animations (particle systems, scrolling 60-fps lists with rich content, parallax, filter effects) are GPU-bound territory. Skia/GPU and Vello exist because someone needed them. The Flutter team didn't pick GPU rendering for fun.

Why we're betting on it anyway: because typical desktop UIs (form-heavy, text-heavy, low-animation) are not GPU-bound. They are layout-bound and text-shaping-bound. tiny-skia is heavily SIMD-optimized internally and benchmarks at 200–400 MB/s of fill rate on modern x86, which is plenty for a 2880×1800 pixel surface at 60 Hz (that's 30 MP/s of writes, well under the budget). Damage tracking — only repainting the rectangle that changed — collapses idle frames to zero work entirely. The bet is that *a CPU rasterizer plus damage tracking plus compile-time scene-graph flattening* is enough for the apps people will actually build.

How we'd know we lost the bet: if at v1 a real app's scrolling stutters on the median user's hardware, or if maintaining 60 Hz on a settings page requires a 10× faster CPU than the user has. The signal is "users are using carbon-native apps and they feel slow."

The escape hatch is the canvas plugin (`carbon-canvas`), which uses `wgpu` for explicit GPU work. Apps that need particle systems or video filters opt into it. The kernel itself never goes GPU.

What revisiting looks like: at v1.0 we want measurable scrolling performance on a fixed test corpus (1k-row table, infinite-scroll feed, animated dashboard, etc.). If those workloads can't hit 60 Hz on a 2020 laptop, we either fix tiny-skia or we accept a niche.

## Bet 3: QuickJS is fast enough for a coordination language

The bet: QuickJS, despite being an interpreter without a JIT, is fast enough as the language that drives UI events, state updates, and plugin invocations. We do not need V8.

Why it might be wrong: V8 is 100×–1000× faster than QuickJS on hot loops. If the JS code is on the rendering hot path (computing layout values, interpolating animations, walking large data structures inside an effect body), the cost is real and visible.

Why we're betting on it anyway: because in a fine-grained reactive framework like Solid, the JS code is *not* on the hot path. The hot path is "a signal updated, the framework called the affected effect, the effect set a property on a node, the renderer composited the new property into the dirty rect." The JS that runs is dozens of nanoseconds of glue per affected node. The expensive work — layout, paint, text shaping — happens in Rust. QuickJS is fast enough for the glue.

The bet is reinforced by the fact that we ship JS as **bytecode**, not source — `qjsc -c` produces a binary that QuickJS reads with a single deserialization pass, no parsing, no AST construction. Cold startup of an entire app's bundle is a few milliseconds.

How we'd know we lost the bet: if app authors discover they need to push hot-path computation out of JS into native plugins routinely, just to maintain 60 Hz. If "the carbon-native answer to perf is 'rewrite this part in Rust,'" we've ceded the developer-experience battle.

What revisiting looks like: instrument apps in real use; track what fraction of frame budget JS consumes. If JS is consistently over 30% of a frame, we've underestimated; consider the `worker fn` analysis (move work off the UI thread), or — last resort — add an opt-in V8 backend, paying the binary-size cost.

## Bet 4: A capability system the developer doesn't hand-write is the actual differentiator

The bet: making capability declarations a *derived* artifact (collected from `@needs` annotations, written into a lockfile, checked in PR diffs) is the feature that makes carbon-native genuinely better than Tauri at security ergonomics. Tauri makes you hand-write a `capabilities/*.json` file; we generate it from the code that uses the capability. The drift between "what the code asks for" and "what the manifest declares" is impossible by construction.

Why it might be wrong: developers might not care. The Tauri capability system, as awkward as it is, has shipped real apps. The marginal value of "automatic" over "manually declared" might be invisible to most developers. Reviewers might not look at the lockfile diff anyway.

Why we're betting on it anyway: because in the projects that grow past a single developer — agency work, OSS with multiple maintainers, enterprise contexts — the difference between "the code asks for `fs.read("/etc")` and the manifest still says `fs.read("./data")`" being a build-time error vs a runtime error matters a lot. It's the difference between catching a privilege escalation in PR review and catching it in production.

How we'd know we lost the bet: if at v1 we have the codegen working but no apps in the wild are using capabilities meaningfully — i.e., the lockfile is just `["fs.read", "fs.write", "net.http", "shell.spawn"]` because everyone wildcards everything. That would mean the granularity isn't paying off.

What revisiting looks like: review the capability surfaces of real apps after v1 ships. If the median app uses 3 fine-grained capabilities, the bet pays off. If it uses 5 wildcard capabilities, the bet failed and we have a Tauri-shape system with extra ceremony.

## Bet 5: The plugin C-ABI can stay stable past v1 without crippling the framework's evolution

The bet: by being careful with the ABI shape — single `carbon_plugin_entry`, `struct_size`-gated forward compat, additive-only minor bumps, well-defined major-bump migration windows — we can let external plugin authors write against a v1 ABI and have their plugins keep working through every minor version of the framework, indefinitely.

Why it might be wrong: every framework that has tried to commit to a stable plugin ABI has eventually found something they had to break. COM works only because each interface is immutable and new functionality lives behind new interfaces; the cost is API sprawl. Linux's ELF symbol versioning works on Linux only. The web platform "doesn't break the web" but pays huge complexity for it.

Why we're betting on it anyway: because the alternative — a "we might break your plugin every minor version" stance — means external plugin authors will not write plugins. The plugin marketplace stays empty. Carbon-native ends up with the four first-party plugins forever. That's a worse outcome than accepting some ABI calcification later.

How we'd know we lost the bet: if at v1.5 we discover we need to break the ABI for a real reason and there are external plugins in the wild. Either we break them (eroding trust) or we add a compatibility shim that grows forever (Tauri 1 to Tauri 2 transition is the cautionary tale).

What revisiting looks like: at every minor release, audit "did we have to add a fallback or a shim because of an ABI commitment?" If the count is zero, we're being too cautious and the ABI is over-frozen. If the count is more than two per release, we underestimated the change rate and need to reconsider whether v1 was the right time to commit.

## Why these five and not others

There are other things carbon-native is betting on (that Solid is the right framework, that TypeScript is the right authoring language, that desktop-only is enough audience), but those are decisions with reversible costs. Adding a Vue adapter at v2 is feasible if we decide we need to. Switching the framework story is hard but not architecturally fatal.

The five above are bets that would cost us the project if they're wrong:

- **Bet 1 wrong** = no architectural differentiation; we're a worse Tauri.
- **Bet 2 wrong** = our apps feel slow; we're a smaller Slint that nobody wants to use.
- **Bet 3 wrong** = the JS layer is a bottleneck; we're stuck either rewriting it in Rust or shipping V8.
- **Bet 4 wrong** = our security story is just bureaucracy; we have no developer-facing reason to exist.
- **Bet 5 wrong** = the plugin ecosystem stays empty; the framework is unusable past the first-party plugins.

Each of these is worth checking honestly at every major release. None of them is settled past doubt; they're just well-supported enough by current evidence that we're committing to them as v1 premises.
