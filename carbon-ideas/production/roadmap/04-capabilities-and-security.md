# 04 — Capabilities and Security

## A. `@needs` static collection

**Problem.** `@needs("fs:read:assets")` is a compile-time annotation; the
build must collect every needs across every file, dedupe, and merge into
the manifest in `carbon.config.ts`. If a file uses an FS API without
declaring `@needs`, that should be a build error, not a runtime
surprise.

**Prior art.**
- *Tauri capabilities v2* — JSON capability files in
  `src-tauri/capabilities/` reference command identifiers; the build
  validates that every invocation has a matching capability.
- *Deno* — runtime flags (`--allow-read=path`); no static collection; a
  prompt at the first violation.
- *Android manifest permissions* — declared in `AndroidManifest.xml`,
  enforced by the OS. Drift between manifest and code is a known
  problem.
- *iOS entitlements* — codesigned at build time; tampering invalidates
  the binary.

**Options.**
1. *Babel pass collects, writes a generated `permissions.json` next to
   the build.* `carbon.config.ts` reads from it. Two files of truth
   risk drift but the generated one is authoritative.
2. *`carbon.config.ts` is the single source; build verifies code
   matches.* Developer writes intent; build fails if code uses anything
   not declared. Tauri-style.
3. *Both — declared + collected, build verifies they match.* Belt and
   braces; double the maintenance.

**Recommendation.** Option 1 with a "lockfile-style" diff — the
generated permissions file is checked into VCS, the build fails if the
collected set differs from the committed file. Same shape as
`Cargo.lock` or `pnpm-lock.yaml`. Reviewers see permission changes in
PRs.

**Effort.** S (build pass) + S (lockfile machinery) = M.

## B. Runtime enforcement

**Problem.** Static collection is necessary but not sufficient. A
malicious plugin loaded at runtime, or a JS string-built path, can try
to escape. Every `native fn` call must check at runtime.

**Prior art.**
- *Tauri v2* — runtime check matches command id against capabilities;
  scoped to window labels.
- *seL4 / Capsicum* — kernel-enforced capability passing; too low-level
  for our needs but a useful reference.
- *Browser sandbox* — process-level isolation; same-origin policy.

**Options.**
1. *Per-call enforcement in the JS runtime.* Each generated `native fn`
   wrapper checks the capability set before invoking. Cheap; trusts JS.
2. *Per-call enforcement in the Rust engine.* Engine receives the call,
   looks up the capability set keyed by window/realm, rejects if
   missing. Cannot be bypassed by malicious JS; one extra hop per call.
3. *Both.* JS rejects most violations early; Rust is the source of
   truth.

**Recommendation.** Option 3, with the JS check as advisory and the
Rust check as load-bearing. The JS check provides good error messages
("you forgot `@needs(\"fs:read\")`"); the Rust check provides safety.

**Effort.** M.

## C. Capability tokens

**Problem.** Some operations need scopes finer than "fs:read" — they
need "fs:read on this specific path." Tokens are how capabilities carry
scope at runtime.

**Prior art.**
- *Tauri v2* scope objects — `{"path": "$APP/*"}` per capability.
- *OAuth scopes* — strings interpreted by the resource.
- *Macaroons* — cryptographically-attenuable tokens; can be narrowed
  but not widened. Used by Hyper, Tarsnap historically.
- *POSIX file descriptors* as capabilities — proven model from Capsicum.

**Options.**
1. *Static scope strings.* `@needs("fs:read:$APP/assets/*")` — pattern
   matched at runtime. Simple; brittle for runtime-computed paths.
2. *Token objects.* `using fd = fs.open(path)` returns a token; further
   ops require the token. Forces capability-passing style; matches the
   `using` DSL keyword.
3. *Macaroon-style attenuable tokens.* A plugin can hand a token to
   another plugin, optionally narrowed. Heavy; needed only if plugins
   delegate capabilities to each other.

**Recommendation.** Options 1 + 2. Static scope strings cover the
common case; tokens cover the dynamic case and integrate with `using`.
Option 3 is parked behind delegation (next section).

**Effort.** Option 1: S. Option 2: M. Option 3: L if needed.

## D. Plugin-to-plugin delegation

**Problem.** Plugin A calls plugin B; plugin B needs `fs:read`. Whose
capability set governs — A's, B's, the union, the intersection?

**Prior art.**
- *Android intents* — caller's permission, then callee's; flagged
  PendingIntent for delegated authority.
- *Browsers* — iframes get their own origin's permissions; postMessage
  is a delegation primitive.
- *Linux setuid* — callee's permissions, with all the historical
  problems that brought.

**Options.**
1. *Intersection.* Plugin B can only do what both A and B are allowed
   to do. Safest; most surprising for plugin authors who expect their
   declared needs to apply.
2. *Callee's permissions.* B needs whatever B declares, regardless of
   A. Familiar; lets a plugin author reason locally.
3. *Explicit delegation tokens.* A passes a token to B saying "I
   delegate fs:read on $APP/data to you." Macaroon-like; needs option C.3.

**Recommendation.** Default to option 2 (callee declares its own
needs), with an explicit `delegate(token, plugin)` primitive for the
narrower-cap case. This is also what Tauri v2 does in practice
(commands declare scopes; callers don't carry caller scope).

**Open questions.**
- Same-origin / same-app assumption? If all plugins ship in the same
  app bundle, intersection is paranoid; if a Carbon app loads
  third-party plugins at runtime, intersection becomes tempting.
- How do `@needs` from plugin A's TSX file relate to the plugin's own
  `plugin.toml` declared needs? They are in different files about
  different actors.

**Effort.** Default M; full delegation L.

## E. Comparison summary

| System | Static decl | Runtime check | Delegation |
|---|---|---|---|
| Tauri v2 | capability files | yes (window-scoped) | per-command scope |
| Deno | flags | yes (per syscall) | none |
| Android | manifest | yes (OS) | PendingIntent |
| Browser | n/a (origin) | yes | postMessage |
| **Carbon (proposed)** | `@needs` collected lockfile | JS + Rust | callee-decl + tokens |
