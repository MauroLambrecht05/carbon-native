# Migrate from Tauri

`carbon migrate from-tauri` is a v1.x command that takes a Tauri 2 project and produces a best-effort carbon-native project from it. Translates the config. Translates the capability declarations. Substitutes plugins where carbon-native has equivalents. Flags everything that won't translate.

The command is half practical tool, half marketing. The practical half is real: a developer with a non-trivial Tauri project who wants to evaluate carbon-native faces a wall — porting their config, their capability declarations, their plugin invocations, and their UI is several days of work *before* they know whether they like the framework. A migration tool collapses the config-and-plugins portion of that work into a single command and lets them focus on the UI port, which is the only part where their judgment is actually needed.

The marketing half is also real, and worth being honest about. A working `carbon migrate from-tauri` is the kind of thing that gets shared. "I tried carbon-native by running this one command on my Tauri project and was up and running in twenty minutes" is a tweet that drives evaluation. We do not ship the command for the tweet, but we acknowledge the tweet is part of why this is worth shipping.

This brief covers what the command translates, what it can't, why it's v1.x and not v1.0, what the failure modes are, and how the implementation honestly compares to Tauri's surface.

## The promise and its bounds

The command's promise: **most of the boilerplate translates; the UI does not**. Tauri's UI is HTML/CSS/JS rendered in a webview; carbon-native's UI is JSX rendered in a CPU rasterizer. There is no automated tool that can take Tauri's HTML and produce equivalent JSX, because the abstractions don't map. CSS pseudo-classes don't have direct equivalents. The DOM events model is different. CSS animations are different. Form components are different. A Tauri app's `index.html` and its accompanying React/Vue/Svelte tree is, for migration purposes, a black box that has to be ported by hand.

What does translate is everything *around* the UI: the project configuration, the build pipeline, the capability declarations, the plugin set, the entry point shape, the development workflow. Tauri has substantial Rust-side code — `src-tauri/` containing the main, the commands, the plugin invocations — that maps reasonably well onto carbon-native's plugin and capability model. That is what the migration tool translates.

The honest framing: **after `carbon migrate from-tauri`, the developer has a carbon-native project with all the config, all the plugins, all the capabilities, and an empty `<Window>` waiting for them to port the UI into**. That's a real saving — probably two to four days of work compared to starting from scratch. It is not "your Tauri app now runs as a carbon-native app." We never claim that.

This framing matters because it sets expectations correctly. A developer running the migration thinks "OK, this is going to scaffold the project and tell me what to do next" and gets exactly that. A developer who thought it would be a one-button port gets disappointed and writes a Hacker News comment. We pre-empt the disappointment with clear copy in the command's output.

## What translates

The high-confidence translations — things that map cleanly enough that the migrated project's config will mostly just work:

**`tauri.conf.json` → `carbon.toml`.** The structural overlap is substantial. App name, version, identifier, window settings, build paths, bundle settings — all map directly. The translation is mechanical: read the JSON, look up each field in a translation table, write the corresponding TOML field. About 70% of `tauri.conf.json`'s schema has a one-to-one carbon-native equivalent; another 20% is "almost equivalent with a small caveat" (carbon's window configuration is structurally similar but has different default values for some fields); the remaining 10% has no equivalent and gets surfaced to the developer.

**Capability declarations.** Tauri 2's capability model is the closest thing to ours in any framework. Their `capabilities/*.json` files declare which permissions a window has; ours declares the same shape in `[capabilities]` blocks in `carbon.toml`. The vocabulary differs — Tauri says `fs:allow-read-text-file`, we'd say `fs.read` with a path scope — but the translation is one-to-many in a way that's resolvable. A Tauri capability of `fs:allow-read-text-file` for paths under `$APPDATA` becomes a carbon capability of `fs.read` scoped to `${appdata}/**`. The translation table is finite; we maintain it as part of the migration tool's source.

**Plugin invocations.** Tauri's `invoke('command_name', args)` pattern in JS maps onto carbon's plugin binding pattern. The migration can't translate this automatically — Tauri commands are user-defined Rust functions, and we'd need the developer to either keep using their Rust code as a carbon plugin or rewrite the commands as carbon plugin functions — but it can *flag* every `invoke` site in the Tauri project and produce a list of "these need attention" entries.

**Bundle configuration.** Tauri's bundling configuration (icons, signing, target formats) maps reasonably onto carbon's. Apple Developer ID configuration, Windows code-signing certificate, the icon source paths — all translate. Some of the more exotic bundle options (custom WiX templates, custom NSIS scripts) flag for manual review.

**Plugin substitutions.** Where Tauri uses an official plugin and carbon-native has an equivalent, we substitute. `tauri-plugin-clipboard-manager` → `@carbon/plugin-clipboard`. `tauri-plugin-fs` → `@carbon/plugin-fs`. `tauri-plugin-dialog` → `@carbon/plugin-dialog`. The substitution table is maintained as part of the migration tool's source. Plugins that have no carbon equivalent (the long tail of community plugins) get flagged with a "this plugin has no carbon-native equivalent; you'll need to port the functionality" entry.

**Build script integration.** Tauri's `package.json` scripts (`tauri dev`, `tauri build`) become carbon-native equivalents (`carbon dev`, `carbon build`). The script names change; the developer's workflow does not.

## What flags but doesn't translate

Things that the migration acknowledges but tells the developer to handle by hand:

**The UI.** Already covered. The migration leaves a placeholder JSX file with a comment block listing the original Tauri project's UI entry points and which framework (React/Vue/Svelte/vanilla) the developer was using. It does not attempt any HTML-to-JSX translation.

**User-defined Rust commands.** Tauri's pattern of writing Rust functions exposed via `#[tauri::command]` and called via `invoke('name')` from JS doesn't have a direct carbon equivalent — carbon plugins have a more structured ABI with capability declarations rather than ad-hoc commands. The migration produces a `MIGRATION_NOTES.md` listing every Tauri command found, and recommends either: (a) keep the Rust code as a custom carbon plugin (template provided), or (b) rewrite each command as a small plugin function in whichever language the developer prefers. Most projects have a few dozen commands; this is real work but not insurmountable.

**Custom protocols.** Tauri's `tauri://` protocol scheme for static assets and the `register_uri_scheme_protocol` API for custom asset handlers don't map onto carbon-native's asset pipeline (which uses content-addressed bundling per `05-build-pipeline/asset-pipeline.md`). Flagged for manual rework. Most projects don't use custom protocols heavily, but the ones that do (large local-asset libraries, audio/video apps) need attention.

**WebView-specific configuration.** WebView2 Group Policy hardening, WKWebView's `decidePolicyFor`, WebKitGTK's settings — all of this is webview-specific and has no carbon equivalent because we don't have a webview. Flagged with a note that explains the architectural difference. Most apps don't touch this; the ones that do are usually deeply webview-coupled and probably aren't a great fit for carbon-native anyway.

**Plugins without carbon equivalents.** The long tail of community Tauri plugins. Flagged in `MIGRATION_NOTES.md` with the original plugin name and a brief description of what it did, sourced from the plugin's manifest. The developer reads the list and decides: write a carbon plugin, find a substitute, drop the feature.

**`updater` configuration.** Tauri's updater protocol differs from carbon-native's (`09-distribution-and-updater/updater-protocol.md`). The basic configuration translates (the public key, the endpoint pattern), but the actual signing key needs to be regenerated for carbon-native's format. Flagged with an inline command (`carbon signer generate updater`) to produce the new key.

## What the output looks like

When `carbon migrate from-tauri` runs in a Tauri project's root, here's what happens:

The command reads the Tauri project structure (`tauri.conf.json`, `src-tauri/Cargo.toml`, `package.json`, `capabilities/*.json` if Tauri 2). It produces:

A new directory (default `carbon/`, configurable via `--out`) containing the migrated project: `carbon.toml`, `package.json`, `src/main.tsx` (placeholder), the relevant config files. The original Tauri project is untouched — migration is non-destructive.

A `MIGRATION_NOTES.md` in the output directory listing, in priority order:

- Items that need attention before the project will run at all (UI port, Rust command porting decisions).
- Items that affect functionality (plugins without equivalents, custom protocol handlers).
- Items that are translations to verify (capability scopes, bundle configurations).
- Items that translated cleanly (informational).

A summary printed to the terminal: "Migrated 47 fields, flagged 8 for review, found 3 plugins without carbon equivalents. See `carbon/MIGRATION_NOTES.md` for details. Run `carbon dev` in the new directory once you've ported the UI."

The developer reads the notes, ports the UI, addresses the flags, and has a working carbon-native project. Realistic time for a medium-sized Tauri project (a few thousand lines of Rust, a 50-component React UI, eight or nine plugins): about a week of focused work, of which about a day is the things the migration tool didn't do for them — the rest is the UI port, which is unavoidable in any migration scenario.

## Why this is v1.x and not v1.0

The honest reasons:

**v1.0 is gated on having something to migrate to that is genuinely competitive with Tauri.** A migration tool is a tax on us — every Tauri project that successfully migrates and then bounces off carbon-native because we're not yet good enough is a developer we've doubly disappointed. v1.0 is the version where we stop apologising. The migration tool ships when we can credibly promise the migrated project is a better place than the original — better dev loop, better cold start, smaller binary, comparable or better security model. Some of these are v1.0 deliverables; others are stable around v1.0 but not landed yet.

**The migration tool's surface depends on stable carbon-native APIs.** If the capability syntax changes between v1.0 and v1.1 (likely, since v1.0 is the first stable version of the security model), the migration tool's translation table changes with it. Shipping the migration tool a version after the stable APIs land means we don't ship a tool that's immediately stale.

**Tauri 2 itself is recent enough that the v1.0 migration audience is small.** Tauri 2 GA'd in late 2024. The audience of "I have a substantial Tauri 2 project I want to migrate" is, as of v1.0 ship, a subset of the audience of "I have a Tauri project at all." A v1.0 migration tool would over-prioritize a small audience at the cost of the rest of the v1.0 work. v1.x ships when the audience is bigger and the tool can be polished without distorting v1.0 priorities.

**The PR magnetism is more valuable when it's not the launch story.** Shipping `carbon migrate from-tauri` at v1.0 launch makes the launch about Tauri instead of about carbon-native. That's the wrong center of gravity. v1.0 launches on its own merits — small, fast, native, capability-first. The migration tool ships in v1.1 or v1.2 and gets its own moment, weeks or months after the main launch, with its own framing.

**The implementation cost is real.** About 4–6 person-weeks for a credible v1 of the migration tool. That's not free; it's a real chunk of engineer-time that, if spent at v1.0, comes out of the v1.0 critical path. v1.x has more headroom.

There's a counter-argument worth acknowledging: the migration tool *is* the conversation-starter that gets developers to evaluate carbon-native at all. If we wait until v1.x, we're missing the moment when most evaluators are looking at us. I take this seriously but think the right answer is still v1.x — we'd rather have a smaller initial wave of evaluators who are evaluating a polished v1.0 than a larger wave evaluating a less-polished v1.0 with a migration tool that doesn't work as well as it should.

## Implementation notes

The migration tool is not a separate executable; it's the `migrate` subcommand of the carbon CLI. Implementation lives wherever the rest of the CLI's source lives (per `01-cli/language-choice.md` — Rust if Option B/D, TypeScript if Option A, Zig if Option C).

The translation logic is data-driven: a YAML or JSON manifest describes the field-by-field translation rules from Tauri to carbon. New translation rules are added as the manifest's content; the code that applies them stays small. This shape lets the migration tool evolve as both Tauri and carbon-native evolve, without requiring a code change for every translation rule update.

The plugin substitution table is similarly data-driven. A `plugins.json` (or similar) lists Tauri plugin names alongside carbon equivalents (or `null` if there is no equivalent). The table is maintained in the docs site's repo (so docs and migration both reference the same source), updated whenever a new first-party plugin lands or a community plugin reaches enough adoption to warrant a substitution rule.

Tests for the migration tool are golden-output tests: a small corpus of "representative Tauri projects" (probably synthetically constructed rather than scraped from real codebases for licensing reasons) sits in the test suite, and the migration tool runs against each one with the expected output committed alongside. When the migration tool's behavior changes, the goldens are updated by hand and reviewed.

Edge cases the migration tool needs to handle gracefully:

- A Tauri project with no `tauri.conf.json` (older versions, or a misconfigured project). The tool fails with a clear error.
- A Tauri 1.x project (predates the v2 capability model). The tool reads what it can and produces a `MIGRATION_NOTES.md` that's much longer because more things are flagged.
- A monorepo containing a Tauri project as a subdirectory. The tool detects the project root and operates relative to it.
- A Tauri project with custom commands that have argument types we can't reflect on. The tool flags each command without trying to be clever about types.

## What about migrating *from* carbon-native?

A natural symmetric question: should we ship `carbon migrate to-tauri` for developers who try carbon-native and decide Tauri is the better fit? The answer is no, but the reasoning is worth being clear about.

Migration tools are an investment, and the investment is justified when it lowers a real barrier for a real audience. The audience for "I tried carbon-native and want to migrate to Tauri" is small and self-selecting — they decided carbon wasn't right for them, which is fine, but they don't need a tool to help them leave; they can hand-port. The audience for "I have an existing Tauri project and want to evaluate carbon-native" is bigger because they're evaluating, not committed.

We do, however, document how to migrate *away* from carbon-native in a docs page ("Switching to a different framework"). It explains the data shapes (`carbon.toml` is a TOML file you can read, the capability lockfile is auditable, the plugins are real native libraries) and points toward Tauri/Electron/Slint as the most plausible alternatives. This is honest documentation; it's also a trust signal. Frameworks that make leaving easy are the ones developers are willing to start with.

## What success looks like

`carbon migrate from-tauri` ships in v1.1 or v1.2. A representative set of public Tauri 2 projects (we'd test against, say, the official Tauri 2 examples plus 5–10 popular community projects with permissive licenses) migrate cleanly to carbon-native projects that build, run, and bundle. The `MIGRATION_NOTES.md` output is consistently useful — developers report that the prioritized flags helped them know what to do next. At least one published case study exists of a real Tauri-to-carbon migration with timing data.

What "shipping" doesn't promise: that every Tauri project migrates in a day, that the UI port is automated, that no Tauri-specific feature has zero equivalent. The migration is a tool, not a teleporter.

## Open sub-questions

1. **What's the exact v1.x version this ships in?** v1.1 is plausible if the v1.0 → v1.1 cycle is short (a few months) and the implementation can land in that window. v1.2 is more realistic. v1.5 is too late — the migration audience moves on. Probably aim for v1.1 with v1.2 as fallback.
2. **Do we ship a similar migrate-from-electron tool?** The audience is much larger but the migration is much harder (Electron's Node.js APIs have no carbon equivalents; the UI port is harder; the plugin substitution table is mostly empty). My instinct is no for v1.x; the cost-benefit doesn't pencil. v2 if there's demand. Worth flagging because someone will ask.
3. **Should the migration tool be open source standalone?** Right now it's a subcommand of `carbon`. Could it also live as a standalone npm package or a web tool ("paste your `tauri.conf.json`, get a `carbon.toml`")? The web-tool version is a small effort and would be useful for developers who want to evaluate before installing carbon. Probably yes for v1.2 polish, with the standalone tool generating from the same translation table as the CLI subcommand.
4. **How do we keep the translation table current as Tauri evolves?** Tauri 2.x will continue evolving. New capability kinds, new config fields, new plugin patterns. We need either a maintenance commitment (a designated maintainer reviews Tauri release notes and updates the table) or a community process (PRs to the translation table accepted from external contributors). Probably both.
5. **What about Tauri 3 if it lands?** Tauri 1 → Tauri 2 was a substantial migration on its own. If Tauri 3 lands during our v1 cycle, we'd need to decide whether to support migration from both or just the latest. Probably just the latest, with a deprecation notice on the older translation rules.

These can wait. The shape above is what v1.x ships.
