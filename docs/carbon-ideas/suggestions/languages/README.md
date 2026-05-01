# Languages — Index

This folder catalogs general-purpose programming languages worth knowing about when designing a Tauri-like framework (Rust core + webview + plugins + sync). Each topic file picks winners and explains why.

DSL-style languages (policy DSLs, IDLs, config languages, shader languages, query languages, etc.) are catalogued in the parallel `suggestions/dsls/` folder. This folder is strictly about languages you could plausibly *write a program in*.

## Files in this folder

1. **[systems-cores.md](./systems-cores.md)** — Rust, Zig, Odin, Jai, C3, Hare, Nim, D, Vale, Hylo, Mojo, Cone. Trusted core, FFI shims, hot paths.
2. **[verified-and-safe.md](./verified-and-safe.md)** — Ada/SPARK, Austral, Pony, F\*, Lean 4, Idris 2, Coq/Rocq, Agda, Dafny, ATS. Correctness-first niches.
3. **[functional-and-typed.md](./functional-and-typed.md)** — OCaml, F#, Haskell, Roc, Gleam, ReScript, Grain, Unison, Koka, Effekt, Elm, Scala 3 (Caprese). Type-safe modeling, build tools, frontend alternatives.
4. **[concurrent-and-network.md](./concurrent-and-network.md)** — Erlang, Elixir, Gleam (BEAM), Go, Crystal, Pony. Sidecars, sync servers, fault-tolerant companion services.
5. **[numerical-and-array.md](./numerical-and-array.md)** — Julia, Fortran, Chapel, MLton (SML), APL/BQN/K/q. Data-heavy or scientific surfaces.
6. **[embeddable-scripting.md](./embeddable-scripting.md)** — Lua + mlua, Rhai, Steel, Janet, Wren, Fennel, Gluon, Terra. The in-process plugin scripting layer.
7. **[smart-contract-inspirations.md](./smart-contract-inspirations.md)** — Move, Michelson, Aiken, Pact. Concept-level lessons for plugin/permission models — not for direct adoption.
8. **[top-picks-by-role.md](./top-picks-by-role.md)** — Matrix mapping framework roles to top language picks with rationale.

## If you only had time to learn five languages for this framework

Picked unapologetically for the "Tauri-like in 2026" job:

1. **Rust** — non-negotiable. The trusted core, the IPC dispatcher, the build tooling, the Wasm host. Everything orbits this.
2. **TypeScript** (assumed; not catalogued here) — the webview is JS. Its absence from this list is not an oversight; it is the one language you already had.
3. **Lua** (via `mlua`) — the proven, tiny, sandboxable plugin runtime. If your users want to script the app in 200 KB, this is still it.
4. **OCaml** — for build tooling, IR work, parsers, type checkers. The compiler-writer's lingua franca; your eventual schema/codegen tooling will be more pleasant to write here than in Rust.
5. **Elixir** (or Erlang) — when the framework grows a sync/relay backend, BEAM is the cheat code for fault-tolerance and millions of websockets per box. Skip it only if your app is strictly local-first.

Honourable runner-up: **Zig** — keep an eye on it. The cross-compilation story alone (`zig cc` as a C toolchain) makes it valuable even if you never write a line of Zig in production.

## How to read each entry

Every language follows the same six-line shape:

- **Best for** — its one-line role.
- **Superpower** — the specific property that wins.
- **Honest tradeoff** — where it falls short. We are candid here; nothing is perfect.
- **Where it plugs in** — concrete role inside a Tauri-like framework.
- **Maturity** — battle-tested / mature / emerging / experimental / research.
- **Home** — the canonical URL.

Each topic file ends with a "Recommendation" section that picks winners. Read those if nothing else.
