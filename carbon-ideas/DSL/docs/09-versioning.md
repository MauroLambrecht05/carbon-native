# Versioning & ABI

Three independent versions interact at build and run time:

1. **DSL version** — the Babel plugin (`@carbon/dsl-babel`) and runtime
   (`@carbon/dsl-runtime`) version. Lockstep.
2. **Runtime version** — `@carbon/runtime`'s public API and the host
   engine's IPC frame schema.
3. **Plugin SDK version** — the cdylib ABI version each plugin builds
   against (`abi_version` in `plugin.toml`).

A given Carbon app must use one of each. The DSL plugin encodes
compatibility as follows:

## Compatibility matrix

| DSL | Runtime | Plugin ABI | Notes |
|---|---|---|---|
| 0.x | 0.x | 1 | early; major bumps freely; no semver guarantees yet |
| 1.x | 1.x | 1 | semver: minor adds constructs; patch is bug fixes |
| 1.x | 2.x | 1 or 2 | runtime SemVer-major bump independent of DSL |
| 2.x | 2.x | 2 | DSL major if a construct changes lowering shape |

## DSL → Runtime contract

The DSL emits calls to a stable set of runtime functions:

```
__invokeTyped(channel: string)
__drawList(build: ($) => void)
__asset(hash: string)
__workerProxy(id: string)
registerWorker(id: string, fn)
```

Each carries a `__dslAbi` symbol marking its expected DSL major
version. The runtime checks at startup:

```ts
if (__invokeTyped[Symbol.for("dsl-abi")] !== DSL_MAJOR) {
  throw new Error("@carbon/dsl-runtime version mismatch with @carbon/dsl-babel");
}
```

This catches the common case of users upgrading the plugin without
updating the runtime.

## Runtime → Engine contract

The runtime talks to the engine via IPC frames. The frame header is:

```
| u32 magic | u8 frame-version | u8 kind | u16 flags | ... |
```

`magic = 0x42437061` ("BCpa" — Carbon paint abbrev), `frame-version`
is the wire protocol version. The host refuses to handshake with a
runtime whose `frame-version` is outside the host's supported range.
This is independent of the DSL.

## Plugin ABI

`plugin.toml`'s `[runtime]` section declares `abi_version`. The host
loader reads this before `dlopen`ing the cdylib and refuses to load
anything outside the host's supported window (currently `1`).

The DSL plugin uses `abi_version` only for diagnostics — if the user's
generated `.d.ts` was produced by a different SDK major than the host
expects, we surface a warning at build time. The actual ABI gate is
enforced by the host at load time.

## Bumping the DSL major

A DSL major bump is required when:

- A construct's *lowered output shape* changes in a way the runtime
  can't backfill (e.g. `__invokeTyped` changes its signature).
- A construct is removed.
- A diagnostic code is repurposed (we never repurpose codes — old
  codes become reserved-but-unused, new codes get new numbers).

A DSL minor bump is fine for:

- New constructs.
- New runtime helpers added alongside existing ones.
- New diagnostic codes.

A DSL patch is fine for:

- Visitor bug fixes that produce equivalent but different output.
- Diagnostic message wording.

## Co-installed versions

A monorepo with multiple Carbon apps may pin different DSL versions per
app. The plugin's `BuildContext` is keyed on the resolved
`@carbon/dsl-babel` package path so two apps don't share state. The
runtime behaviour is per-app (each app bundles its own runtime).

## Snapshot tests

Every visitor's `__fixtures__/` directory has a snapshot of the
lowered output. A patch-level change that affects the snapshot is a
red flag; a minor change must update the snapshot in the same commit.
This is the easiest practical guard against accidentally breaking the
DSL→Runtime contract.

## Migration helpers

`carbon dsl migrate <from>-<to>` runs codemods bundled with the new
DSL major. Codemods are pure AST rewrites built on the same Babel
infrastructure. We use codemods rather than a "compatibility mode" in
the plugin because keeping legacy lowering behind a flag bloats the
plugin and makes diagnostics ambiguous.
