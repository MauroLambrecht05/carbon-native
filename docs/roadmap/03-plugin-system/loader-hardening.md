# Loader hardening

The instant the host calls `LoadLibraryExW` or `dlopen` on a plugin, the plugin's code is running at host privilege. Whatever happened before that point — the signature check from `signing-and-trust.md`, the manifest verification, the ABI handshake — was the only chance to reject a hostile plugin without giving it a foothold. Once the loader returns a handle, defence shifts from "refuse to load" to "limit the damage of a load that shouldn't have happened."

This document is about the cheap operational hygiene that closes the easiest classes of attack against the loader itself. Not the plugin's code being malicious — `signing-and-trust.md` and the capability system handle that. Not the plugin's code having bugs — `sandboxing-tiers.md` covers the eventual subprocess answer for that. This document is about the *load mechanism* not being the attacker's lever: DLL planting, environment-variable-driven library hijacking, search-path manipulation, the macOS Hardened Runtime story, the symbol-table walker that catches plugins pretending to be more than they are.

This is a feature brief. The mechanisms are well-known across Windows, Linux, and macOS; the work is to install them all in the host's loader and to write the test suite that proves they're installed and stay installed. Most of the weight is in the operational cost — Hardened Runtime requires Apple Developer ID, notarisation, signing infrastructure — and in the test discipline that catches a regression before it ships.

## Threat model

Three loader-shaped attackers, lifted from `carbon-ideas/features/security/07-plugin-abi-security.md`:

- **DLL/dylib planter.** Drops a malicious shared library into a directory the loader searches. The plugin DLL imports `version.dll` (or `libcrypto.so`); the loader's default search path picks up the planter's version before the legitimate one; planter's code runs at host privilege.
- **Environment-variable injector.** Sets `LD_PRELOAD`, `LD_AUDIT`, `DYLD_INSERT_LIBRARIES`, or similar before launching the host process. The dynamic loader honours these variables and loads attacker-controlled code into the host's address space before any plugin even arrives.
- **Symbol-surface widener.** A plugin that exports more than `carbon_plugin_entry` — typically because the author forgot to set visibility flags. The extra symbols can collide with host or libc symbols (preempting a function the host expected to call), or can themselves be the entry point for a second exploit class (a plugin that pretends to be a generic library).

These are not theoretical. Windows DLL planting has been a CVE class for two decades; Linux's `LD_PRELOAD` was a Stuxnet-component vector; macOS's `DYLD_INSERT_LIBRARIES` was the foundation of the OSX/Tigerwasp family. The mitigations for each are well-known and built into the platforms; we just have to use them.

The threat *not* in scope here: a plugin signed by a publisher whose key has been stolen. That's `signing-and-trust.md`'s problem (anti-rollback counter, revocation set, key rotation). The loader can't tell the difference between "legitimately signed" and "signed with a stolen key"; it trusts what the trust layer told it.

## What carbon-native has today

The loader in `runtimes/mini/src/plugin_loader.rs` uses `libloading` to call platform-default `LoadLibrary`/`dlopen`. No flags. No environment scrubbing. No symbol-table walk. No Hardened Runtime requirement.

This is fine for v0.x where the plugin set is the four reference plugins shipped from the carbon-native repo. It is not fine for v1.0 where third parties are publishing plugins to URLs that any developer can install. The work in this brief is what closes the gap.

## Windows: `LoadLibraryExW` with safe search flags

The default `LoadLibraryW` searches a long list of directories — the application's directory, the system directory, the Windows directory, the current working directory, the directories on `PATH`. Any of those directories is a planting target if an attacker can write to it (`PATH` in particular is a frequent foothold because user-writable directories often appear in user-level `PATH`).

The fix has been documented since Windows XP SP2: `LoadLibraryExW` with explicit search flags. The kernel uses:

```c
LoadLibraryExW(
    plugin_path,
    NULL,
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32
);
```

`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR` tells the loader to resolve the plugin's transitive dependencies from the same directory as the plugin DLL itself. `LOAD_LIBRARY_SEARCH_SYSTEM32` permits loading from `C:\Windows\System32` for genuine system DLLs (kernel32, ntdll, etc.) but nowhere else. The PATH directories are excluded entirely; the current working directory is excluded entirely; no user-writable directory is in scope unless the attacker can also write to the plugin's own folder, which they can't — that folder is `${TEMP}/carbon-plugins/<plugin>-<hash>.dll` (per `hot-reload.md`'s copy-to-temp pattern) or the production install location, both of which the host controls.

Two more Windows-side flags worth documenting:

- The plugin DLL itself, when built by the plugin author, should be linked with `/DEPENDENTLOADFLAG:0x800` (which is `LOAD_LIBRARY_SEARCH_SYSTEM32` baked into the DLL's load config) so that even if the host's `LoadLibraryExW` flags somehow weren't set, the DLL's own implicit dependencies still go through the safe search. This is a build-pipeline concern (`05-build-pipeline/`) more than a loader concern, but the kernel's loader can verify the flag is set and refuse plugins that don't have it.
- `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` called early in the host's startup further hardens the host's own implicit DLL loads (any `LoadLibrary` call without explicit flags inherits the default). This costs nothing and closes a class of host-side issues unrelated to plugins. Worth doing as part of the hardening work.

The mitigation also applies to `KnownDLLs` — Windows pre-maps a list of common DLLs at boot, and a hostile plugin can't supplant them. We don't have to do anything special here, but the loader can record the resolved paths of every transitive dependency on first load and assert on subsequent loads that nothing changed; a deviation would suggest the `KnownDLLs` mapping moved, which is a smell. This is belt-and-braces; not v1.0 critical but worth filing as a hardening follow-up.

## Linux: clearing the dangerous environment variables

Linux's dynamic loader (`ld-linux.so`) honours a set of environment variables that an attacker can set before exec'ing the host:

- `LD_PRELOAD`: a list of libraries to load before the program's normal libraries. The classic injection vector.
- `LD_LIBRARY_PATH`: extra directories to search for libraries. Lets an attacker shadow legitimate libc with a malicious one.
- `LD_AUDIT`: an "audit" library that gets called on every dynamic-loader event. A subtler injection mechanism.
- `LD_DEBUG`, `LD_BIND_NOW`, `LD_DYNAMIC_WEAK`: less dangerous individually but each leaks information or alters behaviour in ways that complicate other defences.

The host should clear these from its own environment before any plugin loads. The cleanest place is at the host's main entry point, before any work that might inadvertently load a library:

```c
unsetenv("LD_PRELOAD");
unsetenv("LD_LIBRARY_PATH");
unsetenv("LD_AUDIT");
unsetenv("LD_DEBUG");
unsetenv("LD_BIND_NOW");
unsetenv("LD_DYNAMIC_WEAK");
unsetenv("LD_PROFILE");
unsetenv("LD_USE_LOAD_BIAS");
```

Note this clears them in the host's own process. If the host spawns child processes (subprocess plugins per `sandboxing-tiers.md`, build pipelines, etc.), those children inherit the cleared environment by default. Good.

There's an `AT_SECURE` mechanism in the auxiliary vector that the kernel sets when a process is run setuid/setgid — the loader then ignores `LD_PRELOAD` and similar regardless of the environment. Some hardening guides recommend running the host as setuid to one's own UID just to trigger `AT_SECURE`. That's overkill for our case and has its own complications (capability inheritance, ptrace permission, etc.); plain `unsetenv` is the right level.

The `RPATH`/`RUNPATH` discipline applies to the plugin author rather than the host: plugins should be linked with `RPATH=$ORIGIN` (resolve transitive deps relative to the plugin's own location) and never with a user-writable absolute path. The plugin's build pipeline (`05-build-pipeline/`) enforces this; the host's loader can verify on load by reading the plugin's `.dynamic` section and refusing plugins with a suspicious `RUNPATH` (one that points outside the plugin bundle's own tree).

## macOS: Hardened Runtime + notarisation

macOS has a stricter discipline than Linux for the same class of attacks. The `DYLD_INSERT_LIBRARIES` environment variable is the macOS analogue of `LD_PRELOAD`. The mitigation isn't `unsetenv` — though we should do that too — it's the **Hardened Runtime**.

A binary signed with the Hardened Runtime entitlements set (`--options=runtime` to `codesign`) declares to the OS that it does not want unsigned libraries injected, does not want `DYLD_INSERT_LIBRARIES` honoured, does not want JIT pages without explicit entitlement, and does not want unsigned executable memory. The OS enforces these regardless of the environment the binary is launched in. An attacker who sets `DYLD_INSERT_LIBRARIES=evil.dylib` and launches the host gets nothing — the variable is silently ignored.

For the host (`carbon-mini.exe`'s macOS build) this means:

- The host binary is signed with a Developer ID Application certificate.
- The signing uses `codesign --options=runtime` so the Hardened Runtime flag is set.
- The binary is notarised by Apple (uploaded via `notarytool`, scanned for malware, signed by Apple as having passed). Notarisation is required for any app distributed outside the App Store on macOS 10.15+.
- The host's `Info.plist` declares only the entitlements actually needed; in particular, it does NOT declare `com.apple.security.cs.allow-dyld-environment-variables` or `com.apple.security.cs.disable-library-validation`. Either of those would re-open the injection door.

For the plugin (`.dylib` files) similar discipline:

- Each plugin dylib is signed with the publisher's Developer ID.
- The signature uses `codesign --options=runtime` for consistency, even though the runtime flag mostly applies to the host.
- The plugin is notarised (or in the v1.0 model, the bundled tar containing all platform binaries is notarised as one unit).

The cost of all this is real. Apple Developer ID is $99/year. The `notarytool` round-trip takes a few minutes per upload. The plugin author who doesn't have an Apple Developer account can't ship a macOS plugin — full stop. We document this clearly; we don't try to pretend macOS plugin distribution is free.

There's a fallback for development: the host's dev-mode build (`cargo run` from `runtimes/mini/`) can be left unsigned. Hardened Runtime is a release-build concern. The plugin author's `cargo build --release` of their own plugin doesn't sign it; the dev host doesn't enforce the signature. The full discipline only kicks in at the production-distribution boundary.

`dlopen` on macOS gets called with `RTLD_NOW | RTLD_LOCAL`:

- `RTLD_NOW`: resolve all symbols immediately, not lazily. Catches missing-symbol errors at load time rather than first-call. Lazy resolution is also a small attack surface (an attacker who can write to a different position in the search path between load and first call gets a window).
- `RTLD_LOCAL`: symbols from the loaded dylib don't enter the host's global namespace. A plugin can't accidentally (or maliciously) preempt a libc symbol the host calls.

These flags work the same on Linux. The host uses them on both platforms.

## The symbol-surface walker

Per `abi-design.md`, every Carbon plugin exports exactly one symbol: `carbon_plugin_entry`. Anything else is either a bug (the plugin author forgot to set visibility flags on internal helpers) or a smell (the plugin is being used as a generic library, which it shouldn't be).

The loader, after `dlopen` succeeds and before calling `carbon_plugin_entry`, walks the loaded library's exported-symbol table and refuses to proceed if the surface is wider than expected. The implementation is platform-specific but conceptually simple.

**Linux (ELF):** Walk the `.dynsym` section. For each symbol, check binding (`STB_GLOBAL` or `STB_WEAK`) and type (`STT_FUNC` or `STT_OBJECT`). Reject the plugin if any global symbol other than `carbon_plugin_entry` is exported with default visibility. The standard libc init/fini functions (`_init`, `_fini`, `_start` if it accidentally got exported, `__libc_start_main`-related stubs) are allowed-listed; everything else is suspicious. The check uses `objdump`-equivalent logic, but in-process via the `goblin` crate or hand-rolled ELF parsing.

**Windows (PE):** Walk the export table (the `IMAGE_EXPORT_DIRECTORY` in the PE header). Refuse if more than one named export exists. Ordinal-only exports are allowed (they're typically generated by the linker for backwards compat) but flagged in the log.

**macOS (Mach-O):** Walk the export trie in the `LC_DYLD_INFO_ONLY` load command. Refuse on the same criteria.

The walker is about 200 lines of code per platform if hand-rolled, or about 50 lines per platform using `goblin` (which knows all three formats). The cost is one-time at load: a few hundred microseconds for a typical plugin DLL, dominated by the `read` syscalls to bring the relevant section into memory. Lost in the noise of the rest of the load sequence.

What the walker explicitly *does not* check: the import table. A plugin that imports symbols from `kernel32.dll` and `vcruntime140.dll` is normal; a plugin that imports from random DLLs is unusual but not categorically wrong. The export table is where the discipline lives.

The walker emits a structured log line on each load: `plugin loaded carbon-clipboard-1.2.4 surface=1`. On the rare reject case: `plugin rejected carbon-bad-actor surface=12 reason=excess_exports symbols=[evil_helper, scratch_buffer, ...]`. The inspector surfaces these prominently.

Plugin authors who hit a false positive (their build pipeline emitted an extra symbol because they forgot `-fvisibility=hidden` or `#[cfg(not(test))]`) get a clear error message pointing at the SDK's documentation page on symbol stripping. The Rust SDK ships with `-Cstrip = symbols` enabled by default in release builds; the Zig SDK with `-fvisibility=hidden --export carbon_plugin_entry`; the C/C++ tier-2 examples document the equivalent.

## What the loader does, end to end

Putting all the pieces together, the host's plugin-load sequence is:

1. The plugin's URL/path was resolved earlier; the bytes were verified against the manifest's sha256 and the publisher's signature (`signing-and-trust.md`); the anti-rollback counter checked.
2. On Windows, the verified bytes are copied to `${TEMP}/carbon-plugins/<plugin>-<hash>.dll` (`hot-reload.md`'s copy-to-temp).
3. The host calls `LoadLibraryExW` (Windows) or `dlopen` with `RTLD_NOW | RTLD_LOCAL` (Linux/macOS) and the appropriate safe search flags.
4. The symbol-surface walker reads the loaded library's export table and refuses if anything other than `carbon_plugin_entry` is exposed.
5. On macOS, the loader verifies (via `SecCodeCheckValidity`) that the loaded dylib's code signature is intact — Hardened Runtime catches most tampering, but the explicit check is cheap and belt-and-braces.
6. The host calls `dlsym` for `carbon_plugin_entry` and then calls it, passing the `CarbonHostV1` v-table.
7. The plugin fills `CarbonPluginV1` and returns. The host reads the v-table and the command/event tables.
8. The host calls `on_ready`. The plugin is now `Ready`.

If any step fails, the load aborts cleanly: the dlopened library is dlclosed; the temp file is deleted on Windows; a structured error is emitted; the plugin's state is `Failed` (a terminal state that requires a fresh `add` or `reset` to retry). Crucially, no partial state is left behind — a half-loaded plugin shouldn't be in an ambiguous "kind of loaded" condition.

## What this costs in code and discipline

Engineering work:

- Windows `LoadLibraryExW` + flag plumbing through `libloading` (which doesn't expose the flags directly; we either patch the crate, vendor a fork, or call the Win32 API directly). About a week, mostly in shaving the libloading abstraction.
- Linux `unsetenv` block in main + `RUNPATH` checking on load. A day.
- macOS `RTLD_NOW | RTLD_LOCAL` + Hardened Runtime documentation + signing pipeline integration. A week, plus the operational setup of the signing infrastructure (which is `09-distribution-and-updater/code-signing-cloud-hsm.md`'s problem).
- Symbol-surface walker, three platforms via `goblin`. A week, plus a week of test coverage (we need a fixture plugin per platform that exports too much, to verify the walker rejects it).
- Integration tests: per-platform CI that builds a known-good plugin, a known-bad-symbol-surface plugin, a known-bad-`RUNPATH` plugin, and verifies the loader does the right thing on each. A week.

Total: about 4 person-weeks plus the operational signing setup, which is nontrivial. The discipline thereafter is "every loader change re-runs the test fixtures." This is the kind of code that's easy to regress accidentally — a refactor that simplifies the load path can silently drop a flag — so the test suite is the load-bearing artefact, not the implementation.

The operational-signing piece intersects with `09-distribution-and-updater/code-signing-cloud-hsm.md` (cloud HSM for the publisher key) and `09-distribution-and-updater/code-signing-strategy.md` (the broader signing story). The plugin loader's hardening doesn't depend on cloud HSM existing yet; it only needs the publisher key to sign with. But the hardened-runtime + notarisation pipeline for the host binary itself is a real piece of `09`'s scope.

## What we explicitly don't do

A few things sound like they belong here but don't:

- **Sandboxing the loaded plugin in a separate process.** That's `sandboxing-tiers.md`'s subprocess tier. Loader hardening is about making the *load itself* safe; the in-process plugin is still trusted post-load (in tier 1) or escapes to tier 2 with a different set of disciplines.
- **Refusing plugins that link against specific dangerous libraries** (e.g. `libssl.so` directly, instead of using the host's broker). The capability system is the right place to enforce that, not the loader. A plugin that links libssl is fine if it never makes a network call without `net.http` granted; the loader doesn't know enough to make that call.
- **Per-plugin namespace isolation via `dlmopen` on Linux.** This loads the dso into a separate link map, isolating its symbols from the host's. It's a real defence-in-depth, but the implementation is fiddly and the wins are narrow given we already use `RTLD_LOCAL`. Filed as a v2 hardening idea; not v1 scope.
- **Just-in-time runtime patching of plugin code.** Some hardening frameworks rewrite syscalls in the loaded library. Way out of scope; opens its own attack surface.

The discipline is "ship the well-known platform mitigations, prove they're installed via tests, document the operational requirements clearly." Not "build novel sandboxing." That's the right level for v1.0; the next-tier defences live in `sandboxing-tiers.md` and `04-security-and-capabilities/`.

## Open sub-questions

1. **Does the symbol-surface walker run on every load or just on first-install?** Every load is safer (catches a tampered binary that passed signature check via cosmic-ray flips); first-install is cheaper. Probably every load — the cost is microseconds and the audit trail benefits from "we always verified."
2. **What's the exact allow-list of permitted exported symbols beyond `carbon_plugin_entry`?** Linux's `_init`/`_fini` and the Rust startup symbols (`__libc_start_main` is *imported*, not exported, so this is mostly about Rust's panic landing pad). Worth enumerating once and freezing.
3. **How does the loader detect a `RUNPATH` that points outside the plugin bundle on Linux?** Reading `.dynamic` is straightforward; deciding what counts as "inside the bundle" is plugin-distribution-dependent. Probably "the directory containing the plugin's primary `.so` and its declared sidecar paths only." Document.
4. **Do we ship a `carbon plugin verify <bundle>` CLI command** that runs the same loader checks against a bundle without actually loading it? Useful for plugin authors verifying their build is hygienic before publishing.
5. **What's the plan when a future Windows version changes `LoadLibraryExW`'s flag semantics?** Microsoft has done this before. The host's loader code should pin a documented behaviour and check at startup that the flags actually do what the documentation says — a tiny self-test that catches the day a Windows update rewrites the rules.
