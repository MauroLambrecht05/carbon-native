# 03 — Plugin system

Carbon-native is a small kernel and a set of native plugins. That sentence is the project's whole identity. The kernel — `carbon-mini.exe`, around 1.5 MB at v1 — opens a window, runs the layout engine, paints into a pixel buffer, and runs JavaScript. Everything else — audio, image decoding, HTTP, SQLite, system tray, notifications, file dialogs, OS keychain, biometrics, clipboard, GPU canvas — is a native shared library that ships separately and is loaded only if the app declares it needs it.

The plugin system is therefore the seam where the framework's promise is kept or broken. If plugins are easy to write, easy to ship, easy to trust, and stable across versions, the kernel can stay small forever and the ecosystem grows. If any of those four properties fails, plugins stop being a way to distribute functionality and start being a tax — and people respond by demanding the missing things go back into the kernel, which is exactly what the binary-size budget cannot afford.

This epic is the body of work that takes plugins from "it works on my machine, with the four reference plugins, in the carbon-native repo's own Cargo workspace" to "external authors publish plugins, app authors install them, the host verifies them, and the framework can keep evolving without breaking what's already shipped."

## Why this is its own epic

Two reasons. First, plugins are the only mechanism the kernel has for staying small. Bet 1 in `00-the-frame/the-five-load-bearing-bets.md` — that a 1.5 MB kernel is meaningfully better than a 5 MB one — is sustainable only if the things that *aren't* in the kernel are still pleasant to consume. If "the carbon way to do HTTP" requires the developer to compile their own Rust crate, copy `.dll` files around, and update three config files, nobody will use plugins; everyone will demand HTTP go in the kernel; bet 1 falls. The plugin epic protects bet 1.

Second, plugins are where the *security* story lives, not the code-signing-the-installer story. The capability system in `04-security-and-capabilities/` operates on plugins, because plugins are where capability-gated work happens (the JS app code is too small a surface and runs too far from any syscall to need its own capability ladder). The decisions here — what the permission shape is, how trust is established, what gets sandboxed and when — are upstream of every other security choice. Bet 4 in `the-five-load-bearing-bets.md` (capability codegen as the actual differentiator vs Tauri/Electron) hangs off this epic.

There's a third quieter reason: the plugin ABI is a *commitment*. Once external authors are writing against it, breaking it has costs we don't yet pay. Bet 5 — that we can keep the plugin C-ABI stable past v1 without crippling the framework's evolution — gets cashed in this epic. If we get the ABI shape wrong now, every minor version after v1 either breaks plugins (eroding trust) or accumulates a compatibility shim that grows forever.

## What this epic covers

Every choice that affects how a `.dll`/`.so`/`.dylib` is authored, signed, distributed, loaded, called, hot-reloaded, and eventually unloaded. Concretely:

- The shape of the plugin ABI itself — what symbols a plugin exports, what v-table the host hands it, how forward compatibility works.
- Which languages the project supports for writing plugins, at what tier of polish, with what migration path between tiers.
- The permission model — what kinds of capabilities exist, how plugins request them, how apps grant them, how the host enforces them.
- The distribution format — what the bytes look like that move from a plugin author's machine to an app developer's machine and on to a user's machine.
- The sandboxing tier model — when a plugin runs in-process, when it runs in a subprocess, whether WASM ever enters the picture.
- Hot reload during development — how a plugin author can `cargo build` and see results without restarting the host.
- Loader hardening — DLL planting, `LD_PRELOAD`, symbol-surface walking, and the rest of the cheap operational hygiene.
- Signing and trust — ed25519, anti-rollback, publisher keys, key rotation.
- Resource handles — the opaque-ID pattern that lets plugins own long-lived resources without exposing pointers across the FFI.
- Versioning policy — three independent axes (ABI, wire, SDK semver) and the rules that govern each.
- Inter-plugin RPC — whether plugins can call each other, and if so under what discipline.
- The shape of an eventual marketplace — static-file index, SaaS, or none.

This epic does NOT cover what the build pipeline does to compile a plugin (`05-build-pipeline/` and `01-cli/plugin-subcommands.md`), what the kernel binary does at startup (`02-binary-size-and-cold-start/`), or what shipping a *signed installer* of an app looks like (`09-distribution-and-updater/`). The plugin epic is about the contract between host and plugin and the lifecycle around it; everything else is downstream tooling that consumes that contract.

## Files in this epic

The CHOICE files come first, because every other decision in this epic depends on at least one of them. Within the choices, ABI shape is the most upstream, because permission model, hot reload, signing, and versioning all assume a particular ABI surface.

- **`abi-design.md`** — **CHOICE.** Single `carbon_plugin_entry` v-table, the current per-hook symbol set, or both during a migration window. The answer determines what every plugin exports and how the host calls in.
- **`language-tiers.md`** — **CHOICE.** Which languages get a first-class SDK at v1.0, which wait for v1.1, which sit at community-supported tier, which are politely declined. Covers Rust, Zig, C/C++, C#, Go, and the recurring "TypeScript plugin" proposal (which is a category error per `carbon-ideas/SDK/ARCHITECTURE.md`).
- **`permission-model.md`** — **CHOICE.** Structured kinds (`fs.read: paths=[...]`) like the SDK doc proposes, named tags (`allow-read-clipboard`) like the cross-language scaffolds reach for, or both layered with one as the host-enforced ground truth and the other as the author-facing UX.
- **`distribution-format.md`** — **CHOICE.** Single signed tar containing per-platform dylibs, npm-shaped per-platform packages, or a bespoke registry from day one.
- **`sandboxing-tiers.md`** — **CHOICE.** In-process forever (the cheap, fast path), or commit now to a tiered model with subprocess and eventually WASM as opt-in tiers. The single most consequential decision in the epic.
- **`hot-reload.md`** — Feature brief. Drop-state then `Persist`. The Windows file-lock workaround. Why production builds disable it.
- **`loader-hardening.md`** — Feature brief. `LoadLibraryExW` with safe search flags, clearing `LD_PRELOAD` on Unix, walking the exported-symbol table, requiring Hardened Runtime on macOS.
- **`signing-and-trust.md`** — Feature brief. ed25519 signing, anti-rollback counter, the publisher-key model, system trust store, key rotation.
- **`resource-handles.md`** — Feature brief. `Handle<T>` + TC39 `using` + `FinalizationRegistry` fallback + leak detection.
- **`versioning-policy.md`** — Feature brief. ABI version + struct-size forward compat + the one-minor compat-shim window for major bumps. The policy that has to be written before anyone external is using the ABI.
- **`inter-plugin-rpc.md`** — **CHOICE.** Ship in v1 at all? If yes, host-mediated only? Cycle detection?
- **`marketplace-shape.md`** — **CHOICE.** Static-file index hosted on a CDN at v1.5, full SaaS marketplace at v3+, or never.

## What's deliberately not in this epic

- **The actual capability codegen pipeline** — that's `04-security-and-capabilities/codegen-pipeline.md`. The plugin epic decides what permissions *exist*; the security epic decides how they are derived from `@needs` annotations and written into the lockfile.
- **The CLI verbs that plugin authors interact with** — `carbon plugin create/add/sync/build/publish` are described from the CLI's point of view in `01-cli/plugin-subcommands.md`. This epic specifies what each verb produces and consumes; the CLI epic specifies how they're wired into the command surface.
- **The IPC wire format details** — `carbon-ideas/SDK/docs/03-ipc-protocol.md` describes the framing and the MessagePack model. That's the host-to-TS pipe shape, not the host-to-plugin v-table; it lives mostly in `05-build-pipeline/` and `04-security-and-capabilities/`. The plugin ABI is in-process and uses the v-table directly, no framing involved.
- **The mock-host test harness** (`carbon-plugin-test`) — a piece of dev tooling that lets `cargo test` run a plugin against a fake host. It's mentioned here for completeness but the design lives in `10-devtools-and-testing/plugin-test-harness.md`.
- **The plugin SDK's own internal design** — the `carbon-plugin` Rust crate's macros, types, and re-exports. This epic specifies the *contract* the SDK upholds; the SDK's internal shape is the SDK author's problem.

## Reading order

If you've never thought about the plugin system before, read in this order:

1. **`abi-design.md`** — the most upstream decision. Everything else is downstream.
2. **`sandboxing-tiers.md`** — the second most upstream decision. In-process-forever vs tiered shapes the entire ABI design and constrains what hot reload, signing, and inter-plugin RPC can mean.
3. **`permission-model.md`** — what the host enforces on plugin behaviour.
4. **`language-tiers.md`** — who can write plugins.
5. **`distribution-format.md`** — how plugins move between machines.
6. **`signing-and-trust.md`** + **`loader-hardening.md`** — the operational hygiene, paired because they share an attacker model.
7. **`versioning-policy.md`** — what we promise to plugin authors past v1.
8. **`hot-reload.md`** + **`resource-handles.md`** — dev-loop and resource-management feature briefs.
9. **`inter-plugin-rpc.md`** + **`marketplace-shape.md`** — the "do we even ship this?" choices that can wait.

If you're trying to ship v1.0, the load-bearing files are abi-design, sandboxing-tiers, permission-model, distribution-format, signing-and-trust, and versioning-policy. The others are either dev-loop polish (hot-reload), v1.x scope (resource-handles, inter-plugin-rpc), or v1.5+ scope (marketplace-shape).

## Status snapshot

What works today:

- Plugins compile as `cdylib` and load via `libloading` from absolute paths. Four reference plugins exist and work: `carbon-clipboard` (~221 KB DLL), `carbon-image`, `carbon-audio`, and `carbon-fast-math`.
- The plugin loader is at `runtimes/mini/src/plugin_loader.rs`. It uses per-hook exported symbols today (`carbon_plugin_register`, `_before_paint`, etc.) — this is the shape `abi-design.md` proposes to migrate away from.
- `plugin.toml` exists as a manifest with capability declarations as strings; the app's `carbon.toml` grants them via `[plugins.<name>] capabilities = [...]`. There is no granularity (you grant `clipboard`, not `clipboard.read: types=["text/plain"]`); there is no schema validator; there is no closed kind set.
- Plugin commands dispatch through the JS engine via per-cookie callbacks. This is the in-process direct-call path, no IPC framing involved.
- Per `Cargo.toml`, plugins live as `path = "../../packages/carbon-clipboard"` workspace deps inside the carbon-native repo itself.

What doesn't work today:

- There is no signing of plugin binaries. The host loads whatever `.dll` is at the configured path, no verification.
- There is no anti-rollback, no publisher-key model, no system trust store integration.
- Loader hardening is not in place — Windows uses default `LoadLibrary` flags; Unix doesn't clear `LD_PRELOAD`; macOS doesn't enforce Hardened Runtime; nobody walks the exported-symbol table.
- Hot reload doesn't exist. `cargo build` in a plugin folder does nothing visible until the host is restarted.
- There is no ABI versioning enforcement. A plugin built against an older host will load, may run, may crash; no friendly error.
- There is no plugin distribution path for external authors. The bundle format is undefined; `carbon plugin install <url>` doesn't exist.
- There is no inter-plugin RPC, no resource-handle helper machinery, no leak detection, no devtools panel for handles.
- The `Persist` trait is conceptually defined in `carbon-ideas/SDK/docs/04-lifecycle-and-hot-reload.md` but not implemented anywhere.

What's half-finished:

- The `plugin.toml` parser exists but the schema is open (any string capability is accepted); there is no `carbon plugin check`.
- The `carbon-fast-math` plugin demonstrates the `rquickjs::Class` binding pattern for exposing JS-callable Rust types. It works but the pattern isn't documented as the recommended path.
- `requires_host_abi` does not exist as a `plugin.toml` field; the host has no ABI-version handshake.

## Guardrails that apply to this epic

These are rules every file in this epic must honour. They come from `_archive/00-triage-synthesis.md§4` and the load-bearing bets:

- **No raw pointers in the ABI surface.** Every long-lived resource crosses the boundary as an opaque `Handle<T>` (generation:slot u64). This is what makes the future tiered-sandboxing story possible without an ABI break.
- **No plugin-side closures captured by the host.** The host never holds a function pointer obtained from the plugin past the call that produced it. Forces stable v-table slot dispatch.
- **Per-frame plugins must stay in-process.** The math is simple: 5 µs subprocess IPC × 10 plugins × 144 fps = 7 ms per frame, which is half the frame budget. `before_paint`/`after_paint` plugins are in-process forever.
- **No string-keyed dispatch on host APIs.** Integer cap-handle table only. ~1 ns per check. String-keyed or per-call HMAC kills the perf differentiator.
- **No panics across the FFI boundary.** Rust plugins built with `panic = "abort"`; SDK wraps every callback in `catch_unwind`.
- **Hot reload is dev-only.** Production builds disable it via cargo feature. It's a code-execution channel.
- **Manifest is `plugin.toml`, not `[package.metadata.<framework>]` in `Cargo.toml`.** Cross-language ground truth — Zig, C, C++, C# can't share a Cargo metadata block.
- **No Wasmtime in the kernel.** Around 3–8 MB busts the 1.5 MB budget. WASM as a sandboxing tier (if it ever lands) goes in a plugin or in a separate binary — never in the kernel.

## What v1.0 success looks like

A third party can write a plugin in Rust, declare its permissions in `plugin.toml`, sign it with their ed25519 key, publish it as a signed tar at a URL, and have an app developer install it via `carbon plugin install <url>`. The install verifies the signature against a known publisher, checks the ABI version, and writes a lockfile entry. The host loads the plugin via `LoadLibraryExW` with safe flags, checks the symbol surface, runs the entry, intersects requested with granted permissions, and routes calls. If the plugin crashes, the host catches the panic and quarantines the plugin. If the developer rebuilds the plugin in dev mode, the new binary swaps in within 500 ms with state dropped (or preserved if the plugin opted into `Persist`). When carbon-native ships its next minor version, the same plugin keeps working without recompilation.

We are not at any of those today. The work in this epic is what gets us there.
