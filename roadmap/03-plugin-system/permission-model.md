# Choice: structured kinds, named tags, or both layered?

The permission model is the shape of the contract between a plugin (what it asks for), an app (what it grants), and the host (what it enforces). It's the thing that turns "this plugin needs to read files" from a vague disposition into a thing a code reviewer sees in a diff, a static analyser flags when it drifts, and a runtime check refuses when it's exceeded. Bet 4 in `00-the-frame/the-five-load-bearing-bets.md` — that capability codegen is the actual differentiator vs Tauri/Electron — is cashed in this file.

There are two real shapes for what a permission *is*. The SDK doc in `carbon-ideas/SDK/docs/02-permission-model.md` and the production roadmap in `carbon-ideas/production/runtime-v1/04-plugin-distribution.md` reach for one (structured kinds with parameters: `fs.read: paths=["./data/**"]`). The cross-language scaffolds in `carbon-ideas/_extracted/` reach for the other (named tags: `allow-read-clipboard`, `allow-net-fetch`). They're not the same thing. They have different ergonomics, different enforcement properties, different audit stories.

This document lays out three options for which shape to pick, what each one buys, what each one costs, and the question for you to decide. **It does not pre-decide.** When you've chosen, tell me which option, and I'll write the consequences into the closed-kind set, the lockfile shape, the codegen pipeline in `04-security-and-capabilities/`, and the host enforcement in the loader.

## What the two shapes actually look like

Take a concrete example: a plugin that reads files matching `./assets/**` and posts notifications.

**Structured kinds** (the SDK doc's shape):

```toml
# plugin.toml
[[permissions.required]]
kind = "fs.read"
paths = ["./assets/**"]

[[permissions.required]]
kind = "notifications.post"
```

```ts
// carbon.config.ts
plugins: [{
  path: "./plugins/sysinfo",
  permissions: {
    "fs.read": ["./assets/**"],
    "notifications.post": true,
  },
}]
```

The host enforces: when the plugin asks for `fs.read("./assets/foo.png")`, the host's broker checks the path against the granted glob and either allows or refuses. The granularity is at the *parameter* level — a plugin with `fs.read: paths=["./assets/**"]` cannot read `/etc/shadow` even if it tries.

**Named tags** (the cross-language scaffolds' shape):

```toml
# plugin.toml
[permissions.required]
tags = ["allow-fs-read-assets", "allow-notifications-post"]
```

```ts
// carbon.config.ts
plugins: [{
  path: "./plugins/sysinfo",
  permissions: ["allow-fs-read-assets", "allow-notifications-post"],
}]
```

The host enforces: the plugin has tag `allow-fs-read-assets`; whether `./assets/foo.png` is in scope is up to the plugin's own honour. The granularity is at the *tag* level — a tag means whatever the plugin's code defines it to mean, which could be "anything under `./assets/**`" or "any path the plugin wants to claim is an asset."

These are very different things, hiding behind the same word "permission."

## Why the difference matters

The structured-kinds shape pushes enforcement into the host. The host owns the parameter validation; a plugin can't lie about what it's reading because the broker checks the path on every call. This is what `04-security-and-capabilities/` calls "capability codegen" — the host's enforcement is *derived* from the plugin's declared scope, machine-checked, and can't drift from the source.

The named-tags shape pushes enforcement into the plugin. A tag is a pre-shared secret between plugin author and app author about what the tag *means*. The host knows the plugin has tag `allow-fs-read-assets`; the host can refuse calls outside that tag's scope only if the host has a separate, hand-coded mapping from tag name to enforcement logic.

The structured-kinds shape is what bet 4 actually requires. The named-tags shape is what Tauri 1 had and what Tauri 2 was built to replace. The cross-language scaffolds in `_extracted/` reach for tags because they're easier to author quickly (just write a string), but the cost lands at audit time and at enforcement time.

## What carbon-native has today

The current `plugin.toml` parser accepts a flat list of strings:

```toml
capabilities = ["fs.read", "clipboard", "notifications"]
```

The app's `carbon.toml` grants them similarly:

```toml
[plugins.sysinfo]
capabilities = ["fs.read", "clipboard", "notifications"]
```

This is the named-tags shape, in its loosest form. There is no parameter scope (the plugin has `fs.read` against the whole filesystem, not against a glob). There is no closed kind set — `capabilities = ["whatever-i-feel-like"]` is accepted. There is no schema validator. There is no codegen.

Today's behaviour is essentially the floor: the host knows the plugin is allowed *something*, but doesn't know what. That's not zero — it does prevent a plugin from *accidentally* doing things the app didn't ask for, in the sense that the SDK's helper functions check the capability list before calling. But it's also the model that produced ten years of Electron CVEs, where "the app has filesystem access" turned out to be unbounded filesystem access in practice.

We need to do something better than today. The question is which of the two real shapes to commit to.

## Option A: structured kinds only, no named-tag layer

The SDK doc's shape. A closed set of `kind` values; each has a parameter shape; the host enforces both. No alias mechanism for plugin authors who want to define a "this is what 'allow-read-clipboard' means" wrapper.

The closed kind set per `carbon-ideas/SDK/docs/02-permission-model.md§2` and the triage in `_archive/00-triage-synthesis.md§5.C PLG-2`:

| Kind | Parameter shape |
|---|---|
| `fs.read` | path glob |
| `fs.write` | path glob |
| `net.http` | URL prefix |
| `net.tcp` | host:port glob |
| `shell.spawn` | program allowlist |
| `clipboard.read` | mime-type glob |
| `clipboard.write` | — |
| `notifications.post` | — |
| `os.info` | — |
| `gpu.compute` | — (handle-based) |
| `rpc.call` | `<plugin>::<cmd>` glob |
| `events.emit_global` | event-name glob |
| `telemetry.emit` | — |

A plugin that wants something not in the set has to add it to the set first. The set is part of the host's stable surface; expansion goes through the same versioning discipline as the v-table.

**What it buys:**
- One canonical shape. Every permission has a parameter contract; every host enforcement reads parameters from the granted scope, not from a tag-to-logic mapping.
- The lockfile is unambiguous. `plugins.sysinfo.permissions = ["fs.read:[\"./assets/**\"]", "notifications.post"]` (or whatever serialization shape we pick) tells a reviewer exactly what the plugin can do.
- Codegen has a simple job. `@needs(fs.read("./data/foo.json"))` in the plugin's TS-side bindings collects into the permission lockfile mechanically; the lockfile is a formatted view of the scope set.
- The audit story is clean. "What can this plugin actually do?" has a precise answer derivable from `plugin.toml` alone.
- It matches Tauri 2's eventual shape (capabilities with parameters, scoped to specific resources), which is what a developer migrating from Tauri 2 expects.

**What it costs:**
- The plugin author types more. Every permission is a `[[permissions.required]]` table with `kind = "..."` and parameters. For permissions without parameters (`os.info`, `notifications.post`), this is more verbose than a tag.
- The closed kind set is a commitment. Adding a new kind (when, e.g., we add a `biometrics` plugin and need `biometrics.authenticate`) requires bumping the kind set and migrating any old manifests that used a hand-rolled tag for it. There's a forward-compat story here (kinds are append-only; old plugins don't see new kinds) but it's still discipline.
- Aliasing isn't free. A plugin that's used in three apps, each with slightly different glob patterns, has to repeat the structure three times. Tags would let the plugin define "allow-read-config" once and three apps grant it without re-specifying paths.
- The `clipboard.read` parameterised by mime-type glob looks odd if the only thing apps will ever say is `["text/plain"]`. The structure is paid for whether or not the parameter is interesting.

**What comparable projects do:**
- **Tauri 2**: capabilities with parameters, scoped per-window. Closed set defined by Tauri; plugins extend via `tauri:` URI scheme. The shape we'd be matching.
- **macOS entitlements**: closed set, fixed parameter shapes, `.entitlements` plist. Apple decides what entitlements exist; you pick from the list. Same shape.
- **Android permissions** (the modern runtime-permission style): closed set with implicit parameter scope (READ_EXTERNAL_STORAGE means "read external storage", no glob). Less granular than what we're proposing.
- **Linux capability(7)**: bitmask-based, closed set (CAP_NET_BIND_SERVICE, etc.). No parameters. Coarser than what we want.

**Effort to ship from current state:** medium. About 5 weeks per `_archive/00-triage-synthesis.md§5.C PLG-2`:
- Write the closed-kind schema validator. 1 week.
- Migrate `plugin.toml` parsing to the structured shape with backward-compat for the string list. 1 week.
- Implement host enforcement (path canonicalisation, glob matching, allowlist checks) for each kind. 2 weeks.
- Write `carbon plugin check` to validate manifest against the closed set. 1 week.
- Migrate the four reference plugins to use structured permissions.

## Option B: named tags only, with a closed tag set

The cross-language scaffolds' shape, hardened. A closed set of tag names (no free strings); each tag has a hand-coded enforcement contract in the host. The plugin declares tags; the app grants tags; the host enforces.

This is what the cross-language scaffolds in `carbon-ideas/_extracted/*/permissions/default.toml` reach for. The scaffold pattern looks like:

```toml
[[permissions.required]]
name = "allow-read-clipboard"
description = "Read text content from the system clipboard"
```

Here the *name* is the permission. The host's enforcement of "what does `allow-read-clipboard` actually let you do" is hand-coded somewhere in the host's source.

**What it buys:**
- Cleanest plugin-side ergonomics. Tags are short strings; declaring a permission is one line.
- Familiar to anyone who used Tauri 1 — Tauri 1's allowlist was a flat list of named features (`["window-show", "fs-read-text-file"]`). Migration ergonomics for ex-Tauri-1 users.
- The cross-language scaffolds were designed around this shape; if we adopt it, the scaffolds work nearly unchanged.
- Tags can encode meaning that's awkward to express in parameters. "Allow this plugin to use the clipboard *only for plain text*" is a tag (`allow-read-clipboard-plaintext`); in structured kinds it's a parameterised mime glob. Both work; tags are pithier.

**What it costs:**
- The host has to *know what each tag means*, which means hand-coded enforcement per tag. This is fine when there are 20 tags; it doesn't scale.
- The audit story is fragile. "What can this plugin do?" reads as a list of tags; understanding what the tags mean requires reading the host's source. Reviewers can't reason from `plugin.toml` alone.
- Tags don't compose. If two plugins both want "read files in their own asset directory," they each need their own tag (`allow-read-assets-foo`, `allow-read-assets-bar`) or they share a tag whose semantics is "read your own asset directory" and the host has to know what "your own" means. Structured kinds handle this with a path glob naturally.
- Codegen is harder. A `@needs(fs.read("./data/foo"))` annotation in the plugin's TS bindings has nothing to map to in the tag world unless the host has a mapping from tag to "what's the path scope this tag implies?" — at which point we've reinvented structured kinds clumsily.
- Tauri 1 explicitly rejected this shape in favour of capabilities for v2. Adopting it now is rebuilding the thing the comparable project just escaped.

**What comparable projects do:**
- **Tauri 1**: named tags. The migration to Tauri 2's capabilities was painful and the explicit rationale was "tags don't compose, tags drift, tags don't audit."
- **Browser permissions** (`Geolocation`, `Notifications`, `Clipboard`): named tags. The browser gets away with this because the set is small (a dozen permissions) and the meaning is constant across apps. Not a model for an extensible plugin ecosystem.
- **VS Code extensions**: closer to tags. A manifest declares `activationEvents` and the extension's `package.json#contributes`. No granular scoping. Reviewers don't generally audit.

**Effort to ship from current state:** small-medium. About 3 weeks: define the closed tag set, write enforcement per tag, write the validator. But the long tail — adding new tags as new plugins emerge, hand-coding their enforcement, keeping documentation in sync with what each tag means — is the real cost, and it never ends.

## Option C: both layered, structured kinds as ground truth

The triage's recommendation in `_archive/00-triage-synthesis.md§2.17`. Structured kinds are what the host enforces. Named bundles are a sugar layer on top of them — the plugin author can define a *named bundle* of one or more structured kinds, and the app can grant the named bundle by name without restating the structure.

```toml
# plugin.toml
[[permissions.required]]
name = "allow-read-clipboard"  # the bundle name (sugar)
kinds = [
  { kind = "clipboard.read", types = ["text/plain", "text/uri-list"] },
]

[[permissions.required]]
name = "allow-net-fetch"
kinds = [
  { kind = "net.http", urls = ["https://api.example.com/"] },
]

[[permissions.required]]
kind = "os.info"  # or just a bare structured kind, no bundle name needed
```

```ts
// carbon.config.ts
plugins: [{
  path: "./plugins/sysinfo",
  permissions: {
    "allow-read-clipboard": true,
    "allow-net-fetch": ["https://api.example.com/"],  // override the bundle's default scope
    "os.info": true,
  },
}]
```

The host enforcement is *only* on the structured kinds. The bundle name is purely sugar — when the app grants `allow-read-clipboard: true`, the host expands that to the structured kinds the bundle declared and enforces those. The bundle name doesn't appear in the runtime check at all.

This is exactly the shape Tauri 2 ended up with: capabilities are the ground-truth (structured), and named bundles (`fs:read-text-file`) are sugar that expand to a specific capability shape.

**What it buys:**
- All the audit-story benefits of structured kinds. The host enforces parameter scopes; the lockfile records the structured kinds; the codegen targets the structured kinds.
- All the authoring-ergonomics benefits of named tags. Plugin authors who think in named-permission terms write a bundle once and reuse it.
- A migration path for the cross-language scaffolds. They keep their tag-shaped surface; the SDK lowers each tag to its structured-kind expansion.
- Tauri 2 parity. Developers migrating from Tauri 2 see the same model.
- The bundles can be *plugin-author-defined* rather than baked into the host. A plugin that ships its own bundles `["allow-read-config", "allow-write-cache"]` doesn't require host-side code per bundle — the host doesn't even know the bundles' names; it sees only the structured kinds at runtime.

**What it costs:**
- Two surfaces to document. "Permission" can mean a structured kind or a bundle, depending on context. We have to be careful in docs to distinguish.
- Slightly more complex parser: `plugin.toml`'s `[[permissions.required]]` accepts either a `kind = "..."` form or a `name = "...", kinds = [...]` form.
- The temptation to grow the bundle vocabulary too quickly. We need a discipline that says "bundles are local sugar; the host knows nothing about them; if you find yourself wanting to share a bundle name across plugins, push it down into a structured kind."

**What comparable projects do:**
- **Tauri 2**: this exact shape. Their `capabilities/*.json` files reference both bundles (e.g. `core:default`, `fs:allow-read-text-file`) and structured permissions. The bundles expand to structured at compile time. We'd be matching this directly.
- **macOS**: somewhat similar. `com.apple.security.app-sandbox` is sort of a bundle (it implies "sandbox is on" with a bunch of structural consequences), but most entitlements are individual bare ones.
- **Android**: ungrouped, mostly. Some permissions are runtime-bundled in the UI but they're still individual entitlements at the manifest level. Less analogous.

**Effort to ship from current state:** medium-plus. About 6 weeks: option-A's work plus the bundle-expansion machinery plus the dual-form parser plus the docs that explain when each form is right.

## What the closed kind set should contain

Independent of A/B/C, here's the proposed closed set carrying forward from the triage and SDK doc — included here so you have a concrete picture of what gets enforced. The set is **append-only after v1.0**; new kinds can be added in minor releases (old plugins never reference them, so no incompatibility), but kinds can never be renamed or removed without an ABI-major bump.

| Kind | Parameter shape | Notes |
|---|---|---|
| `fs.read` | `paths = [glob]` | Path canonicalised at grant; symlinks resolved. |
| `fs.write` | `paths = [glob]` | Same. |
| `net.http` | `urls = [URL prefix]` | Tauri-shape URL prefix matching. |
| `net.tcp` | `endpoints = [host:port glob]` | For non-HTTP TCP work. |
| `net.udp` | `endpoints = [host:port glob]` | Add only if a real plugin needs it. |
| `shell.spawn` | `programs = [allowlist]` | Empty allowlist = no spawn at all. |
| `clipboard.read` | `types = [mime glob]` | Tauri parity. Default `["text/plain"]` if unspecified. |
| `clipboard.write` | — | No interesting parameterisation. |
| `notifications.post` | — | |
| `os.info` | — | |
| `gpu.compute` | — | Handle-based; capability gates the existence of a GPU adapter. |
| `rpc.call` | `targets = ["<plugin>::<cmd>" glob]` | For inter-plugin RPC; see `inter-plugin-rpc.md`. |
| `events.emit_global` | `events = [event-name glob]` | By default plugins emit only under their own namespace. |
| `telemetry.emit` | — | If telemetry plugin lands. |

Per-platform grants (`platforms = ["macos"]`) are a layered restriction: a permission marked `platforms = ["macos"]` is denied on Linux and Windows even if granted. Useful for plugins that have OS-specific paths.

Per-window scoping (`windows = ["main"]`) — a Tauri 2 feature — is **deferred to v2**. v1 grants are app-wide.

## How option C would look in practice

To make the bundle-and-structured layering concrete, here's the SDK's `clipboard` example reshaped:

```toml
# plugin.toml of carbon-clipboard
[[permissions.required]]
name = "allow-read-clipboard"
description = "Read text content from the system clipboard"
kinds = [
  { kind = "clipboard.read", types = ["text/plain"] },
]

[[permissions.optional]]
name = "allow-read-clipboard-rich"
description = "Read rich content (images, URLs) from the clipboard"
kinds = [
  { kind = "clipboard.read", types = ["image/png", "image/jpeg", "text/uri-list"] },
]
```

```ts
// carbon.config.ts
plugins: [{
  path: "./plugins/carbon-clipboard",
  permissions: {
    "allow-read-clipboard": true,
    // didn't grant the rich one; plugin gracefully degrades
  },
}]
```

The lockfile records:

```toml
[plugins.carbon-clipboard]
permissions = [
  { kind = "clipboard.read", types = ["text/plain"] },
]
```

Note the lockfile records the *structured kind*, not the bundle name. The bundle was sugar.

If the plugin author later expands `allow-read-clipboard` to include `text/html`, the bundle's expansion changes. The next `carbon plugin sync` produces a different lockfile entry; the diff shows up in the PR. The reviewer sees "this plugin update added `text/html` to the clipboard read scope" and decides whether to approve. Drift is impossible by construction.

## Comparison table

| Dimension | A: structured only | B: tags only | C: both layered |
|---|---|---|---|
| Audit clarity | high (lockfile is unambiguous) | low (need host source to interpret) | high (lockfile records structured) |
| Authoring ergonomics | medium (verbose for parameter-less kinds) | high (one line per permission) | high (use whichever fits) |
| Codegen friendliness | direct | requires tag→scope mapping | direct (sugar is local) |
| Composition across plugins | natural (parameter scopes compose) | poor (tags drift) | natural |
| Host enforcement | parameter-level | tag-level (hand-coded) | parameter-level (sugar lowers) |
| Closed-set discipline | yes | yes | yes (kinds); soft (bundles are local) |
| Effort to ship | ~5 weeks | ~3 weeks (plus ongoing tag sprawl) | ~6 weeks |
| Match Tauri 2 | yes | no (Tauri 1 was this; rejected) | yes (closest match) |
| Match cross-language scaffolds | requires migration | direct | bundles match scaffold shape |
| Risk of model drift over time | low (set is closed) | high (tag set grows informally) | low (kinds closed; bundles local) |

## What you're actually picking between

The real question is **whether the named-bundle UX is worth one extra week of engineering work and a slightly more complex parser.**

If yes (option C): you get parameter-scoped enforcement, you get author-friendly named bundles, you match Tauri 2, the cross-language scaffolds keep working with minimal change, and the lockfile is unambiguous. The cost is "permissions are two surfaces, document them carefully."

If no, and you want the cleanest model (option A): structured kinds only, no bundle sugar. Plugin authors type more; the model is one surface; everything else is the same. You don't match the cross-language scaffolds' tag-shaped surface, so they need a migration story.

If you specifically want the cross-language-scaffold shape verbatim (option B): tags only. You also accept that audit suffers, the host accumulates hand-coded enforcement per tag, and we're rebuilding the Tauri 1 shape that the comparable project escaped.

Option B is hard to recommend on the merits; the only argument for it is "we want the cross-language scaffolds to work without translation." That's a real consideration but it's also a translation we can do automatically (each scaffold's tag becomes a bundle in option C).

## My recommendation if you want one

You said don't choose for you, so I won't. But I'll flag where I'd lean: **option C, with the closed kind set above as the host-enforced ground truth, and named bundles as plugin-author-defined sugar that the SDK lowers at compile time.**

The reasoning: the marginal engineering cost over option A is one week. The benefits are real — Tauri 2 parity, the cross-language scaffolds keep working with light translation, plugin authors get nice bundle names without sacrificing audit. The risks are also bounded — bundles are local sugar; if we get the bundle UX wrong, we can revise it without breaking the structured-kind ground truth.

Option A is defensible if you want one thing to document and you trust plugin authors to type the parameters out every time. It's the cleaner end state if you don't care about migration ergonomics from Tauri 1 / cross-language scaffolds.

Option B is what we'd pick if we'd never seen Tauri's history. We've seen Tauri's history.

But the call is yours. Tell me which, and I'll wire it across `04-security-and-capabilities/codegen-pipeline.md`, `04-security-and-capabilities/lockfile-design.md`, the closed-kind enum, and the `plugin.toml` schema.

## Open sub-questions

Whatever you pick, these need answers downstream:

1. **What's the path-glob syntax exactly?** `**` for recursive? `?` for single-char? `[abc]` for char classes? Tauri-style or Bash-style? Pick one syntax library (`globset`?) and freeze.
2. **How does `${cache}` and similar variable expansion work in path globs?** `${cache}/foo/**` should canonicalise per-platform to the right cache directory. Variable expansion happens at *grant* time, not call time, so the canonical path is recorded in the lockfile.
3. **Do `optional` permissions deliver `Option<Token>` or always-present `Token` with an "is granted" check?** The SDK doc shows `Option<Token>`; the cross-language scaffolds use the latter. Both work; pick one and stick.
4. **How are permission denials surfaced to the user at runtime?** A plugin that asked for an optional capability and didn't get it should *not* spam the log every call. The right pattern is "fail once at init, structured event to JS, JS shows the permission prompt."
5. **What's the policy for new `kind` values added between minor releases?** Append-only; old plugins never reference new kinds; new kinds can be added without a major version bump. But the docs need to make this explicit so plugin authors don't think the set is fixed forever.

These can wait until you've picked a model.
