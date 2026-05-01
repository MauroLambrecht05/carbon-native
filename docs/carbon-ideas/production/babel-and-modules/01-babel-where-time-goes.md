# 01 — Where Babel Spends Time, and What's Faster

## Problem

Babel is correct but slow. The DSL pipeline runs on every save in `carbon dev`. For Carbon's typical project (50–500 TSX files, each 100–600 LOC), Babel's per-file cost compounds into seconds of latency that the developer feels directly. We need a quantitative picture of where time is spent and which alternatives are credibly faster.

## 1. Where Babel spends time

Babel's pipeline has four stages. From profiling work shared by the Babel team, the SWC announcement post, and the Rspack/Rolldown benchmark threads, the typical distribution on a real TS/TSX file is roughly:

| Stage | % of wall time | Why |
|---|---|---|
| `@babel/parser` (parse → AST) | 30–45 % | JS-implemented Pratt-ish parser; allocates ~10 objects per token; TS/JSX modes add branches in the hot loop. |
| `@babel/traverse` (visitor walks) | 25–40 % | Path objects allocated per node visit; scope tracking re-walks subtrees; visitor merging across plugins. |
| `@babel/generator` (AST → code + sourcemap) | 15–25 % | String concatenation through a `Printer` class; sourcemap mapping push per token. |
| Plugin bodies (your visitors) | 5–15 % | Usually small; for Carbon's DSL with `native fn`/`draw`/`on` rewrites, closer to 15 %. |

Concrete number: on a 1 KLOC TSX file, Babel 7 with `@babel/preset-env`+`@babel/preset-typescript`+`@babel/preset-react` lands around **40–80 ms wall time** on a 2024-class laptop CPU. Multiply by 200 files: **8–16 s cold rebuild**.

For comparison (numbers from the SWC, esbuild, Oxc, and Rolldown announcement posts and the public `web-infra-dev/oxc` benchmark suite, normalized to single-file transforms of equivalent code):

| Tool | Relative speed vs Babel | Notes |
|---|---|---|
| **SWC** (`@swc/core`) | **~20× faster** (Vercel's original 2020 number was ~17×; current `@swc/core` v1.x is 20–30× on TSX) | Rust, single-threaded per file; `swc_ecma_parser` + `swc_ecma_visit` |
| **esbuild** | **~50–100× faster** for parse+print, but limited transform surface | Go; aggressive parallelism |
| **Oxc** (`oxc_parser` / `oxc_transformer`) | **~50–75× faster** for parse; transformer ~3× faster than SWC where implemented | Rust, allocator-arena (`oxc_allocator`); youngest of the three |
| **Sucrase** | ~20× faster, but limited to a hand-tuned subset of TS/JSX | Single-pass, no full AST |
| **Rolldown** (Oxc-based bundler) | Bundling 5–10× Rspack-class | Demonstrates Oxc viability at scale |

**Why Rust wins:**
- AST nodes are flat structs in a typed-arena allocator — no per-node `new Object()`.
- Visitors are dispatch tables, not chained `enter`/`exit` lookups.
- String interning for identifiers (`Atom` in SWC, `oxc_span::Atom`) avoids hashing identical names repeatedly.
- The whole pipeline is monomorphized; the JS pipeline pays megamorphic-call costs throughout.

**Why JS plugin overhead compounds:** when you have N plugins, Babel merges visitors and dispatches through them per node. Every node visit costs N hash lookups. Carbon's DSL alone adds ~6 visitors (`native fn`, `native signal`, `draw`, `on`, `@needs`, `using`, `worker fn`, `asset`) — call it ~10× the per-node overhead of an unplugged pipeline.

## 2. Migration paths off Babel without rewriting every visitor

The visitor IP — what `native fn` becomes, how `draw` lowers, how `on` wires events — is the actual asset. Migration paths are scored by how much of that JS visitor code survives.

### 2.1 SWC plugin in WASM

SWC supports plugins compiled to WASM (`swc_plugin_runner`, `swc_plugin` Rust crate; the `cargo new --lib` + `swc_plugin_macro::plugin_fn` template). A plugin gets an SWC AST, returns a transformed AST, runs sandboxed via Wasmer.

- **Visitor reuse:** zero — must be Rust. SWC's `Fold`/`VisitMut` are not Babel's `path.replaceWith`.
- **Performance:** native-class. Per-file overhead measured in single-digit ms.
- **Distribution:** a `.wasm` artifact + a thin npm wrapper.
- **Pain:** SWC's plugin ABI was stabilized only as of `swc_core` 0.90+ (mid-2023) and still bumps occasionally; plugins must match the host's `swc_core` version. The "AST schema version" warning is a real operational burden.

### 2.2 Oxc plugin in WASM

Oxc's transformer is younger; the plugin story is less mature than SWC's. As of training, Oxc is positioning around (a) a Rust-internal plugin trait for in-tree transforms and (b) a forthcoming JS-host API similar to Rspack's loader interface. There is no equivalent of SWC's WASM plugin runner shipped today — it is on the roadmap.

- **Visitor reuse:** zero. Rust only, and the API is moving.
- **Performance:** the best of the three in microbenchmarks.
- **Distribution:** unsettled.
- **Pain:** API churn. Carbon should *track* Oxc, not commit to it before its plugin ABI ships v1.

### 2.3 Rolldown's Babel-ESM compatibility

Rolldown (Oxc-based bundler from the Vite team) advertises a Rollup-compatible plugin API and is experimenting with running select Babel plugins via an interop shim. This is not a license to keep the DSL plugin as-is forever — the shim runs Babel-the-library inside the Node host, paying Babel's full cost for those plugins. It is a *transition tool*, not a destination.

- **Visitor reuse:** 100 % short-term.
- **Performance:** still Babel speed for those plugins.
- **Use:** the migration ladder, not the rooftop.

### 2.4 esbuild's plugin API limitations

esbuild's plugin API is intentionally narrow: `onResolve`, `onLoad`, no AST access. You can return transformed source, but you must produce that source yourself — esbuild won't lend you a typed AST. For Carbon's DSL, this means running Babel (or another transformer) inside an `onLoad` plugin, which inherits Babel's cost. esbuild is not a real migration target for the DSL pass; it can be a bundler choice.

### Ergonomics comparison

| Path | Visitor reuse | Speed | ABI stability | Distribution | Recommended for |
|---|---|---|---|---|---|
| Stay on Babel | 100 % | 1× | Stable | npm | DSL pass v1 |
| SWC plugin (WASM) | 0 % (rewrite) | ~25× | Improving, version-pinned | `.wasm` + npm | DSL pass v2 |
| Oxc plugin | 0 % (rewrite) | ~40× | Unstable | TBD | Watch only |
| Rolldown shim | 100 % short-term | 1× | Bridge | npm | Transition |
| esbuild plugin | 0 % (no AST) | n/a | Stable | npm | Not viable for DSL |

## Recommended direction

- **Now:** instrument Babel with `process.hrtime` per pass and per visitor to get *Carbon's actual* numbers; the public benchmarks above are indicative, not exact.
- **v1.0:** replace `@babel/generator` and `@babel/preset-env`/`preset-typescript` for the *output* pipeline with `@swc/core` (see `02`). Keep `@carbon/babel-plugin-dsl` on Babel.
- **v2.0:** port the DSL visitors to a Rust plugin atop `swc_core`, distribute as napi-rs prebuilds with a WASM fallback (see `02` and `05`).

## Open questions

- Which TS features does the DSL plugin actually depend on at the AST level? If it never inspects types, it can target the post-typecheck pure-syntax IR — making either SWC or Oxc trivially viable.
- Is there value in maintaining a Babel-compatible visitor *spec* in TS even after the Rust port, so plugin authors can prototype in JS? Probably yes; see `06`.

## Effort sizing

Profiling: 2 dev-days. Output-pass swap to SWC: 1–2 dev-weeks including source-map composition and parity tests. Native Rust DSL plugin port: 6–10 dev-weeks for a frozen DSL spec; double if the spec is still in flux.
