# 04 — Node-Module Plugin Model

## Problem

Carbon's plugin SDK is Rust + Zig. Native, sandboxed, performant — and a small world. npm has ~3 million packages and the largest population of plugin authors of any ecosystem. Carbon needs a coherent model for consuming Node-shaped plugins without losing the native tier's properties (sandboxing, performance, capability gating).

## 1. Node plugin model

### Package shape

A Carbon plugin authored as a Node package declares its surface in a top-level `carbon` field in `package.json`:

```json
{
  "name": "@scope/carbon-plugin-foo",
  "version": "1.4.2",
  "main": "dist/index.js",
  "carbon": {
    "apiVersion": "1",
    "kind": "transform",            // transform | renderer | asset | command | language
    "entry": "dist/plugin.wasm",    // or "dist/plugin.js" or "dist/plugin.node"
    "runtime": "wasm",              // wasm | js | native (napi)
    "capabilities": [
      "fs.read:**/*.tsx",
      "fs.write:.carbon/cache/**"
    ],
    "dslSpec": ">=1.2 <2",
    "engines": { "carbon": ">=1.0" }
  },
  "files": ["dist"]
}
```

The `carbon` field is the source of truth; `main` exists only so Node tooling can install the package without choking. Carbon's loader reads `carbon` directly.

The shape is deliberately a superset of `package.json` rather than a sibling `plugin.toml`, because:
1. npm tooling (Renovate, Dependabot, snyk, audit) all index `package.json`. A sibling file is invisible to them.
2. `package.json` survives `npm publish` without configuration.
3. The `engines` and `peerDependencies` mechanisms already encode compatibility — Carbon should reuse them, not invent parallels.

### Distribution

**npm as the primary registry.** Reasons:
- Existing infrastructure (mirrors, CDNs, provenance attestations, deprecation, scoped namespaces).
- Existing client tooling that users already have (`npm`, `pnpm`, `yarn`, `bun`).
- Lockfile interop: a Carbon project that uses Node packages already has a `package.json`; adding `package-lock.json` / `pnpm-lock.yaml` is automatic.

**Carbon registry (`registry.carbon.dev`-shaped) as a secondary, curated index.** It does not host packages — it points to them on npm or git. It exists for:
- Discoverability (curated lists, categories, official badges).
- Verified-publisher attestations (Carbon team signs the entry, not the package).
- Cross-references to native-only Rust+Zig plugins that don't live on npm.

This mirrors how `crates.io` coexists with curated awesomeness lists, or how Rust's `cargo search` is supplemented by `lib.rs`. Don't fragment the artifact namespace; do curate the discovery namespace.

**Git URLs as a tertiary tier** for development and forks. `carbon plugin add github:user/repo#ref` should work via the same resolver path as npm.

### Versioning

Plugins use semver. Carbon's host enforces:
- `engines.carbon` for host compatibility.
- `carbon.apiVersion` for plugin-API compatibility (a major-version integer; bumped only on breaking ABI changes).
- `carbon.dslSpec` semver range for DSL version (only relevant for `kind: "transform"` plugins).

A plugin pinned to `apiVersion: "1"` runs unchanged across all Carbon `1.x.y` hosts. `apiVersion` bumps to `"2"` only when Carbon releases a major.

### `carbon-plugins.lock`

A new lockfile sits alongside `package-lock.json`. It is *not* a re-implementation; it's a **cross-cutting integrity manifest**:

```toml
# carbon-plugins.lock (TOML for human diffability)
schema = 1

[[plugin]]
name = "@scope/carbon-plugin-foo"
version = "1.4.2"
source = "npm"                       # npm | registry | git
resolved = "https://registry.npmjs.org/@scope/carbon-plugin-foo/-/...tgz"
integrity = "sha512-..."             # tarball hash, same as npm
provenance = "sigstore:..."          # if available
runtime = "wasm"
artifact_hash = "blake3-..."         # hash of the loaded artifact (.wasm/.node/.js bundle)
capabilities = ["fs.read:**/*.tsx", "fs.write:.carbon/cache/**"]
api_version = "1"
```

Reasons for a separate file:
- `package-lock.json` does not record artifact-level hashes for sub-files; we need the `.wasm` hash specifically, not just the tarball hash.
- Capability declarations need a place to be reviewed in code review; making them a top-level lockfile field forces visibility.
- A plugin installed from the Carbon registry or a git URL doesn't appear in `package-lock.json` at all.

Generated and updated by `carbon plugin add/remove/update`; checked into VCS; CI fails if drift is detected.

## 2. JS-only plugins

For utilities that don't need native — string formatting, JSON manipulation, validation, schema work, codemods, generators — JS is the right authoring language. Carbon needs to run them somewhere.

### Two execution venues

**(a) Node worker pool (the same pool used for Babel/SWC tasks).**

- Cheapest to implement (workers already exist).
- Inherits Node's full standard library — plugins can use `fs`, `path`, `crypto`, etc.
- Sandbox is *trust-based*: capabilities are enforced by Carbon wrapping `fs` etc. before the plugin loads. Best-effort, not adversarial-safe.
- Performance ceiling: V8-class. Mature JIT, large heap, mature GC. Per-task overhead ~0.3 ms with `piscina`.

**(b) Embedded V8 isolate via `deno_core` / `rusty_v8`.**

- Adversarial-safe sandbox: no fs, no net, no process unless explicitly granted.
- Multiple isolates per process; cheap to create (~1 ms each).
- Smaller standard library (no Node built-ins unless polyfilled — `deno_core` ships a curated polyfill set).
- Performance ceiling: same V8, but cold-start is faster than spawning a Node worker; warm-start is comparable.

**Recommendation:** ship venue (a) as the default for JS plugins (simpler, full Node semantics) and venue (b) as the opt-in `runtime: "isolate"` for plugins that declare strict capability sets and benefit from the long-lived isolate model (see `07`).

### Performance ceiling for JS-only plugins

- A pure-JS plugin in venue (a) runs at JIT speed. For pure computation (AST manipulation, string transforms), this is within ~3–5× of Rust.
- A JS plugin that calls into Carbon's native bridges (e.g., `carbon.hashFile()` exposed via `napi-rs`) gets near-native speed for the bridged operation, JS speed elsewhere.
- The dominant overhead is *startup* (cold imports), not steady-state. The isolate pool design (`07`) addresses this.

### Realistic latency budgets

| Plugin tier | Cold start | Per-call overhead | Typical task latency |
|---|---|---|---|
| Native (.node via napi-rs) | ~5 ms (dlopen) | ~1 µs | ~1 ms for ~1 KB AST |
| WASM (Wasmtime) | ~10 ms (compile, cached) | ~5 µs | ~2 ms for ~1 KB AST |
| JS in worker pool | ~50 ms (import) | ~0.3 ms | ~5–10 ms for ~1 KB AST |
| JS in isolate | ~2 ms (warm), ~30 ms (cold) | ~0.05 ms | ~3–8 ms for ~1 KB AST |

JS-only plugins are 5–10× slower than native, which is acceptable for utilities and unacceptable for hot-path transformers. The plugin manifest's `kind` field steers placement.

## Recommended direction

- Adopt `package.json:"carbon"` as the manifest. Don't invent a sibling file.
- Adopt npm as the primary registry; carbon-registry curates.
- Ship `carbon-plugins.lock` for integrity + capability tracking.
- Support three runtimes from day one: `wasm` (preferred), `js` (worker pool), `native` (napi-rs). Decline to support raw `node-gyp` builds in v1 — too much pain (see `05`).

## Open questions

- Should the manifest support multiple entry points per kind (e.g., one plugin shipping both a transform and a CLI command)? Probably yes, via `carbon.entries: { transform: ..., command: ... }`.
- How does a Carbon plugin declare *which versions of Carbon's own native APIs* it imports? `peerDependencies` on `@carbon/sdk-types`? An explicit `carbon.sdkVersion`?

## Effort sizing

Manifest spec + parser: 1 dev-week. npm resolver + lockfile generator: 2 dev-weeks. Worker-pool runner: 1 dev-week. Isolate runner via `deno_core`: 2–3 dev-weeks. Total v1: ~6–7 dev-weeks for the basic Node plugin model.
