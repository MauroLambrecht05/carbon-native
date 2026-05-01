# Type generation

The DSL is type-driven. `import { ping } from "@plugins/clipboard"` — the idiomatic-TS replacement for the old `native fn ping = clipboard.ping` keyword form — works only if `tsc` (and the developer's editor) can resolve the import to a real `.d.ts` file describing what `ping` returns and what arguments it takes. That `.d.ts` doesn't come from somewhere else; the framework generates it from the plugin's `plugin.toml` plus the plugin's annotated source (Rust functions marked `#[command]`, Zig functions marked `@command`). Type generation is the build-pipeline-adjacent feature that walks every plugin in the project, extracts the wire shape of every command and event, maps the native types to TypeScript, and writes one `.d.ts` per plugin into `.carbon/types/plugins/`. The developer's editor picks up these files via a paths-mapping in `tsconfig.json`; the DSL pass validates names against `plugin.toml`; CI fails if the generated types are stale.

The pitch is small but load-bearing: without type generation, plugin commands are typed by hand-written `.d.ts` files that drift from the actual plugin source on every change. With it, the type surface is derived, machine-checked, and regenerable. The drift is impossible by construction.

This file is the feature brief. It describes the pipeline (`plugin.toml + source → .d.ts`), the source-extraction rules (using `syn` for Rust plugins and a Zig reflection emitter for Zig plugins), the emitted shape, the trigger points (when does generation run), and the seam between this feature, the DSL pass, and the rest of the editor-tooling story in `10-devtools-and-testing/`.

The capability-side of the same plugin walk — extracting capability declarations into `.d.ts` form so `@needs(Capability)` decorators get typed checking — lives in `04-security-and-capabilities/capability-codegen.md`. That document and this one share the same source walk; they emit different artifacts. The CLI verb that drives the whole thing is `carbon plugin sync`, scoped in `01-cli/plugin-subcommands.md`.

## What a generated `.d.ts` looks like

For a plugin named `clipboard` with two commands (`read`, `write`) and one event (`changed`), the generator emits `.carbon/types/plugins/clipboard.d.ts`:

```ts
declare module "@plugins/clipboard" {
  export interface Commands {
    read: { args: Record<string, never>; reply: { text: string } };
    write: { args: { text: string }; reply: { ok: boolean } };
  }

  export interface Events {
    changed: { text: string; source: "user" | "app" };
  }

  export interface Config {
    maxLength: number;
  }

  export const permissions: readonly ["plugin:clipboard"];
  export const channel: "clipboard";

  export function read(): Promise<Commands["read"]["reply"]>;
  export function write(args: Commands["write"]["args"]): Promise<Commands["write"]["reply"]>;

  export function onChanged(
    handler: (event: Events["changed"]) => void,
  ): () => void;
}
```

The shape has four parts:

1. **`Commands` interface.** Each command name maps to `{ args, reply }`. The DSL runtime uses these as type parameters when invoking through the wire.
2. **`Events` interface.** Each event name maps to its payload type. `nativeSignal(...)` and `onEvent(...)` look up payload types here.
3. **`Config` interface.** The `[config.schema]` table from `plugin.toml`. The host validates user-supplied config against this shape before passing to the plugin's `init()`.
4. **Direct function signatures.** `read()`, `write(args)`, `onChanged(handler)` — the typed surface the developer's source code actually imports. These are thin wrappers over the wire-protocol invoke layer.

The module declaration form (`declare module "@plugins/clipboard" { ... }`) scopes names to the synthetic import path. The source code looks like:

```tsx
import { read, write, onChanged } from "@plugins/clipboard";

const text = await read();
await write({ text: "hello" });
const unsubscribe = onChanged(({ text, source }) => {
  console.log(`clipboard now ${text} from ${source}`);
});
```

This is plain TypeScript. No DSL keyword, no decorator, no special syntax. The DSL pass's only job is to recognise the synthetic import path during the bundling step and rewrite the imports to wire-protocol calls. Everything else — autocomplete, go-to-definition, error squiggles on bad arguments — is `tsc` reading the generated `.d.ts` exactly the way it would read any other declaration file. The framework gets the full editor experience for free.

## Why generate from `plugin.toml + source`, not just one or the other

We considered three options and the source material (`carbon-ideas/DSL/docs/03-type-generation.md`) settles on the third:

1. **Pure TOML, no source walk.** The generator reads only `plugin.toml`, infers types from a `types` block in TOML. Rejected because TOML's type vocabulary is anemic — describing a discriminated union or a recursive struct in TOML is awkward, and the developer would end up duplicating type information that already exists in the plugin's Rust/Zig source.
2. **Pure source-driven.** The generator runs `cargo expand` (or equivalent for Zig) on the plugin and extracts everything from the source. Rejected because it requires a working Rust toolchain to be present at type-generation time, which adds 5–30 seconds to first-run build (`cargo expand` has to compile dependencies). Also fragile: if the plugin doesn't compile yet, the developer can't get types.
3. **Hybrid.** TOML for command names, event names, channel names, config schema, capability declarations. Source for argument types and return types. Chosen because TOML parsing is microsecond-fast (we're talking sub-millisecond per plugin), source extraction is amortised by `carbon plugin sync` running only when the relevant inputs change, and the developer can regenerate types without compiling the plugin.

The TOML is the manifest of *what* the plugin exposes. The source is the description of *how each thing is shaped*. Together they're complete; separately they're either too restrictive or too expensive.

## Source extraction for Rust plugins

The Rust extractor uses **`syn`** — the canonical Rust crate for parsing Rust source into an AST. The walker visits every `.rs` file in `src/`, finds every `pub fn` annotated with `#[command]`, reads the function signature, and translates each Rust type to TypeScript via a fixed table:

| Rust | TypeScript |
|---|---|
| `String`, `&str`, `Cow<str>` | `string` |
| `i8`, `i16`, `i32`, `u8`, `u16`, `u32`, `f32`, `f64` | `number` |
| `i64` (when JSON-as-bigint), `u64` | `bigint` |
| `i64` (when JSON-as-number; default) | `number` |
| `bool` | `boolean` |
| `Vec<T>` | `T[]` |
| `Option<T>` | `T \| null` |
| `Box<T>`, `Arc<T>`, `Rc<T>` | `T` (transparent) |
| `HashMap<K, V>` (where `K: ToString`) | `Record<K, V>` |
| `BTreeMap<K, V>` | same |
| Named struct with `#[derive(Serialize, Deserialize)]` | `interface { ... }` (recursive walk) |
| `enum` with `#[serde(tag = "type")]` | discriminated union |
| `enum` with all unit variants | `"variant1" \| "variant2" \| ...` |
| `()` (unit) | `Record<string, never>` |
| `Result<T, E>` | `T` (errors travel through the IPC envelope, not the type) |

The walker handles nested types by recursion: `Vec<HashMap<String, MyStruct>>` becomes `Record<string, MyStruct>[]`, and `MyStruct` is emitted as its own interface.

Cases the walker can't handle cleanly:

- **Lifetimes.** A function signature with `&'a str` parameters. Lifetimes are erased in JSON; the TS side sees `string`. The walker drops lifetimes silently.
- **Generics that aren't `Vec`/`Option`/`HashMap`/`BTreeMap`.** A function returning `MyContainer<T>` where `MyContainer` is project-defined. The walker emits `unknown` with a warning pointing at the source line, and the developer is told to either constrain the type or add a manual override in `plugin.toml`'s `[commands.<name>.types]` section.
- **Custom `Serialize` impls.** A struct that doesn't follow `derive(Serialize)`'s default shape. The walker emits `unknown`; the developer overrides.
- **Trait objects (`Box<dyn Trait>`).** Not bridgeable to TS; rejected with an error.

The fallback ladder is "emit `unknown`, warn, allow override." The developer can always fix a misgenerated type by adding a manual entry in `plugin.toml`:

```toml
[commands.complex_query.types]
args = "{ filter: { kind: 'tag' | 'date'; value: string } }"
reply = "Array<{ id: string; score: number }>"
```

The override is a literal TS type string. The generator inlines it into the emitted `.d.ts`. The plugin author retains full control of the typed surface even when their Rust types are too exotic for the auto-extractor.

## Source extraction for Zig plugins

Zig's reflection story is different from Rust's. Zig provides `std.builtin.Type` at compile time, which lets the plugin emit its own type metadata as part of its own build. The pattern (per `carbon-ideas/DSL/docs/03-type-generation.md`'s sketch):

1. The plugin's `build.zig` includes a build step that compiles a small reflection-emitter binary. This binary uses `comptime` introspection to walk every `@command`-annotated function and emit a JSON file describing its signature.
2. `carbon plugin sync` runs the build step, reads the JSON, and feeds it into the same TypeScript-mapping pipeline as the Rust path uses.

The mapping from Zig types to TypeScript is similar to the Rust table:

| Zig | TypeScript |
|---|---|
| `[]const u8`, `[]u8` (UTF-8) | `string` |
| `i8`–`i32`, `u8`–`u32`, `f32`, `f64` | `number` |
| `i64`, `u64`, `i128`, `u128` | `bigint` |
| `bool` | `boolean` |
| `[]T`, `[N]T` | `T[]` |
| `?T` | `T \| null` |
| `*T`, `*const T` | `T` (transparent for owned data; rejected for shared) |
| `struct { ... }` | `interface { ... }` |
| `union(enum) { ... }` | discriminated union |
| `enum { ... }` | string-literal union |
| `void` | `Record<string, never>` |
| `!T` (error union) | `T` (errors through IPC envelope) |

Zig's type system is more forgiving of low-level shapes than Rust's, but the bridgeable subset (data-only structs, enums, basic numeric types) maps cleanly. Anything pointer-shaped beyond the common cases gets the same `unknown`-with-override treatment as the Rust path.

A practical note: Zig is pre-1.0 in 2026 and `std.builtin.Type`'s shape changes between releases. The reflection emitter is pinned to a Zig version; bumping Zig means re-validating the emitter. This is a maintenance cost but not a blocker — the emitter is small (a few hundred LOC) and version-bump pain is roughly once per year.

## How `tsc` finds the generated types

The carbon CLI writes (or modifies) `tsconfig.json` in the user's project on `carbon dev` start and on `carbon plugin sync`:

```jsonc
{
  "compilerOptions": {
    "paths": {
      "@plugins/*": [".carbon/types/plugins/*"]
    },
    "types": ["@carbon/types/global"]
  },
  "include": [".carbon/types/**/*.d.ts", "src/**/*"]
}
```

The path mapping is what makes `import { read } from "@plugins/clipboard"` resolve to `.carbon/types/plugins/clipboard.d.ts` from `tsc`'s perspective. The mapping has no runtime cost — `tsc` uses it for resolution, the bundler uses an esbuild/Bun.build plugin that recognises the `@plugins/` prefix and rewrites imports to runtime invoke calls (`__invokeTyped("clipboard::read")`).

The CLI is conservative about mutating `tsconfig.json`. It writes only the `paths` entry under `@plugins/*`; it doesn't touch the user's `target`, `module`, `strict`, or `include` settings. If the user has a `tsconfig.json` that already contains a `paths` block with conflicting entries, the CLI prints a warning and leaves the file alone — let the user resolve the conflict explicitly.

For users who don't want their `tsconfig.json` mutated at all, the CLI can write to a separate `tsconfig.carbon.json` that they `extends` from their main config. This is the recommended pattern for shared monorepos where a single `tsconfig.json` is checked into version control and shouldn't be touched by tooling.

## Trigger points

When does `carbon plugin sync` run?

- **`carbon dev` start.** Runs once for every plugin in the project. Cold cost: ~50–200 ms per plugin (TOML parse, source walk, type emit). Warm cost (cached output, no input change): ~5 ms per plugin.
- **`plugin.toml` change.** The dev-mode watcher detects the change, runs `sync` for that one plugin, regenerates its `.d.ts`. The TypeScript language service in the editor picks up the new file within a few hundred milliseconds. The user sees autocomplete on the new command name immediately after saving the manifest.
- **Plugin source change.** Same as above. The watcher's set includes annotated source files in each plugin directory (`plugins/*/src/**/*.{rs,zig}`). On change, sync runs only for the affected plugin.
- **`carbon build`.** Runs `sync --check` first. The `--check` mode regenerates types into a temporary directory and compares them to the on-disk versions; if they differ, the build fails with "your plugin types are stale; run `carbon plugin sync`." This catches the case where a developer pushes a plugin source change to CI without regenerating types locally.
- **Optional pre-commit hook.** A scaffolded git hook runs `carbon plugin sync --check` and refuses the commit if types are stale. Off by default; enabled via `carbon plugin sync --install-hook`.

The CI integration is what makes the "drift is impossible by construction" promise hold across teams. Without a CI check, a developer could commit a plugin source change without regenerating types and the consumers would silently break against the stale types. The `--check` mode is the contract.

## What lives in `.carbon/types/`

The full layout under a project's `.carbon/types/` directory:

```
.carbon/types/
├── global.d.ts                    # ambient declarations for DSL helpers (asset, etc.)
├── plugins/
│   ├── clipboard.d.ts
│   ├── filesystem.d.ts
│   ├── sysinfo.d.ts
│   └── ...
├── capabilities/                  # from 04-security-and-capabilities/capability-codegen.md
│   ├── clipboard.d.ts
│   ├── filesystem.d.ts
│   └── ...
└── manifest.json                  # generation-cache fingerprint
```

The `manifest.json` records, for each plugin, the hashes of the inputs that went into the last `sync` (the `plugin.toml`, the annotated source files, the generator version, the type-mapping table version). On a `sync` invocation, the generator computes the new hashes and skips plugins whose inputs are unchanged. This is the same content-addressed-cache pattern as `build-cache.md` and saves the source-walk cost on every dev start.

The `global.d.ts` carries DSL-specific helper types — `asset` is declared as `function asset(path: string): AssetHandle`, `using` keyword integration types, `workerFn` types, etc. It's small (~50 lines) and rarely changes.

The `capabilities/` directory is `04-security-and-capabilities/capability-codegen.md`'s output. It contains capability-typed classes (`class ClipboardRead extends Capability { ... }`) that the `@needs(...)` decorator references. Since the same plugin walk produces both the command-typed and the capability-typed `.d.ts`, the two generators run together as a single pass over each plugin — even though they emit to different paths. Splitting them into two separate walks would double the source-extraction cost for no benefit.

## How `nativeSignal` and `onEvent` resolve payload types

The DSL runtime provides:

```ts
function nativeSignal<T>(channel: string, initial: T): Signal<T>;
function onEvent<E extends keyof Events>(name: E, handler: (event: Events[E]) => void): () => void;
```

These look like ordinary generic functions but the developer doesn't write the type parameters explicitly. The DSL pass rewrites:

```ts
const cpu = nativeSignal("sysinfo::cpu_usage", 0);
```

into:

```ts
import type { Events } from "@plugins/sysinfo";
const cpu = nativeSignal<Events["cpu_usage"]>("sysinfo::cpu_usage", 0);
```

The type parameter is filled in from the plugin's `Events` interface. `tsc` then resolves `Events["cpu_usage"]` through the path-mapped `.d.ts` and the developer gets full type checking on signal reads.

If the channel name doesn't match any event in the `.d.ts`, `tsc` emits an error at the call site ("Property 'cpu_usage' does not exist on type 'Events'"). The DSL pass *also* checks the name against `plugin.toml` (which the runtime side uses for validation), but the editor-time error is `tsc`'s, surfaced exactly the same way as any other type error.

## How initial-value defaults work

`nativeSignal("sysinfo::cpu_usage", 0)` requires the developer to provide an initial value. To avoid forcing the developer to write a sentinel for every signal, the DSL pass reads the parsed `plugin.toml`, looks at `[events.cpu_usage]` for an optional `initial` field, and falls back to a type-derived default:

```
"number" → 0,    "string" → "",    "boolean" → false,
"bigint" → 0n,   "T[]"    → [],    other    → null
```

If the type is `null`-defaulted, the DSL pass also widens the signal type to `T | null` so `cpu()` returns `T | null` instead of `T`. This is a minor type-level adjustment that prevents undefined-on-first-read bugs.

The default-value selection is where the type-string lexer in the DSL plugin earns its keep — it reads the generated `.d.ts` (a tiny lexer over the `Events` interface) to pick the right default. This is the only place the DSL plugin reads the `.d.ts` for correctness; everywhere else, it relies on `tsc` for type checking and only checks names against TOML.

## What the DSL plugin checks vs what `tsc` checks

The boundary matters. The DSL plugin (the build-pass visitor) is fast and operates on the Babel AST; it doesn't do full type checking. `tsc` is slower but knows the whole type universe.

The split:

- **DSL plugin checks** (build-time, fast):
  - Channel name exists in `plugin.toml` (catches typos like `clipboar::read` early).
  - Capability name exists in the capability registry (catches `@needs("clipboard:reed")`).
  - Asset paths exist on disk (per `asset-pipeline.md`).
  - Worker function bodies don't capture UI-thread variables (per `06-dsl/worker-boundary-analysis.md`).
- **`tsc` checks** (editor + CI, slower):
  - Argument types match expected shapes.
  - Return types are used correctly.
  - Generic instantiation is valid.
  - Discriminated-union narrowing.
  - Everything else TypeScript normally does.

The DSL plugin's checks are the ones that need build-time fast-fail. `tsc`'s checks are slower but the developer's editor runs them continuously, so they're felt as fast even though they cost more per check.

## Performance budget

For a project with 5 plugins:

| Phase | Cold | Warm (no input change) |
|---|---|---|
| TOML parse (per plugin) | ~1 ms | cached |
| Rust source walk via syn | ~50–150 ms | cached |
| Zig reflection extraction | ~30–100 ms (compile of emitter) | cached |
| Type mapping + emit | ~5 ms per plugin | cached |
| Manifest fingerprint check | ~1 ms total | ~1 ms total |
| **Per-plugin total** | **~50–200 ms** | **~5 ms** |
| **5-plugin project total** | **~250 ms – 1 s** | **~25 ms** |

The cold cost lands during `carbon dev` startup; it's a one-time tax on session start, paid in parallel with the first-bundle compile. The warm cost is the steady-state cost during a long-running dev session — fast enough to be invisible.

The Rust source walk is the dominant cold cost. `syn`'s parser is fast (~20 MB/s) but compiling it as part of the CLI's dependency closure adds a few seconds to CLI build time. Whether that matters depends on `01-cli/language-choice.md` — if the CLI is Rust, `syn` is a direct dependency and the parser runs in-process; if the CLI is TS-on-Bun, `syn` lives in a small Rust subprocess that the CLI spawns, with ~50 ms per spawn overhead. Either way, the cost is borne once per `sync` invocation, not per file.

## Tools that consume the same generator

Three downstream consumers read the generated `.d.ts` files:

1. **`tsc` and the editor's tsserver.** The primary consumer. Provides type checking, autocomplete, go-to-definition.
2. **The DSL plugin during the build pass.** Reads only the `Events` interface for default-value selection (above).
3. **The tsserver plugin in the VS Code extension** (`10-devtools-and-testing/tsserver-plugin.md`). Wraps tsserver to add carbon-specific diagnostics, including capability-drift detection ("you `@needs` a capability the plugin doesn't declare") and DSL-shape diagnostics ("this `nativeSignal` channel doesn't exist"). The tsserver plugin reads both the generated `.d.ts` and the `plugin.toml` to produce richer diagnostics than `tsc` alone can.

The standalone LSP (Helix, Zed, Neovim) wraps the same diagnostics engine in v1.x. The shared-engine pattern is what makes the type story consistent across editors — the same checks run in VS Code, in Helix, in CI, and in the build pass. ESLint made the opposite mistake (different rule implementations across the build vs the editor); we don't.

## Cross-references

- `01-cli/plugin-subcommands.md` — the `carbon plugin sync` verb, its flags (`--check`, `--install-hook`), and how the CLI orchestrates per-plugin generation.
- `04-security-and-capabilities/capability-codegen.md` — generates capability-typed TS bindings from the same plugin walk. The two generators share the source-extraction pass; they emit to different paths.
- `10-devtools-and-testing/tsserver-plugin.md` — consumes the generated `.d.ts` to add carbon-specific diagnostics in editors.
- `01-cli/build-pipeline-integration.md` — the CLI's `dev`/`build` orchestration, which runs `sync` at the right trigger points.
- `06-dsl/native-fn-future.md` — the DSL-side decision to drop the `native fn` keyword form in favour of typed imports from `@plugins/<name>`. Type generation is what makes that drop possible.

## Failure modes

- **Plugin source doesn't parse.** `syn` rejects the file. The generator skips that plugin, prints a warning ("plugin `foo` source has parse errors; types not regenerated; existing types kept"), and continues with the rest. The developer's editor sees the previous types until the source compiles again.
- **Type that the mapper can't handle.** Emit `unknown` with a warning. Developer overrides via `plugin.toml`'s `[commands.<name>.types]` block.
- **Two plugins with the same name.** Plugin paths must be unique. If the project has `plugins/foo/` and `plugins/foo-test/` both declaring `name = "foo"` in their TOML, the generator errors at the manifest level. Names are global within a project.
- **`plugin.toml` is malformed.** Reported at TOML parse time with a structured error. The generator skips that plugin.
- **The generated `.d.ts` exceeds the ~1 MB editor performance threshold.** Rare (would require thousands of commands or deeply nested types) but possible. If detected, the generator prints a warning and suggests splitting the plugin or pruning the typed surface.
- **The user manually edits a generated `.d.ts`.** The next `sync` overwrites their edits. The header of every generated file reads `// AUTO-GENERATED. DO NOT EDIT. Run \`carbon plugin sync\` to regenerate.` to discourage this.
- **A plugin removes a command.** `sync` regenerates the `.d.ts` without that command. Source code that imports the removed command gets a `tsc` error. CI fails. This is correct: the developer is told their code uses a removed command.

## Realistic implementation effort

- TOML parser + manifest schema validation: ~2 dev-days (TOML is well-understood).
- Rust source walker via `syn`: ~1 dev-week.
- Zig source walker via reflection emitter: ~1 dev-week.
- Type mapping + TS emitter: ~3 dev-days.
- Manifest fingerprinting: ~2 dev-days.
- Watch-mode integration (debounced regenerate on TOML/source change): ~3 dev-days.
- `--check` mode for CI: ~2 dev-days.
- Property tests for type round-tripping: ~3 dev-days.
- Pre-commit hook installer: ~1 dev-day.
- VS Code path-mapping detection / tsconfig writer: ~3 dev-days.

**Total: ~5 dev-weeks** for the full type-generation pipeline. Per the triage synthesis (`_archive/00-triage-synthesis.md§CLI-3`), the goal is "new plugin author writes a command in `plugin.toml`; types appear in IDE within 200 ms; misspelt cap names show squiggle." That target is comfortably within reach with the budget above.

## What ships when

- **v0.5**: TOML parsing, Rust source walker, type emitter, manifest fingerprinting, `carbon plugin sync` CLI verb, basic `--check` mode. Generated `.d.ts` works in VS Code via path mapping. Pre-commit hook is documented but not auto-installed.
- **v0.5**: Babel-side drift check — if `plugin.toml` mentions a command that's not in the generated `.d.ts`, the build fails.
- **v1.0**: Zig source walker via reflection emitter.
- **v1.0**: tsserver plugin in the VS Code extension picks up the generated types and adds capability-drift diagnostics (consumes both this generator's output and `04-security-and-capabilities/capability-codegen.md`'s).
- **v1.x**: Standalone LSP wrapping the same diagnostics engine for Helix/Zed/Neovim.
- **v1.x**: Watch-mode hot-reload of types in the running editor (today the editor needs to re-resolve modules; faster propagation requires a small editor extension).

## What carbon-native specifically gets out of this

The user-facing pitch: a developer adds a command to a plugin's `plugin.toml`, saves; within 200 ms their editor offers autocomplete on the new command. They typo the channel name; the editor squiggles. They forget to declare a capability the command needs; the editor squiggles ("plugin `foo`'s `read` requires capability `foo:read`, but your `@needs` doesn't include it"). They push a plugin source change to CI without running `sync` locally; CI fails with a clear "run `carbon plugin sync` to regenerate types" message.

Compare:

- **Tauri**: hand-written `.d.ts` for invoke shapes; drift is common; requires CI checks the user has to write themselves.
- **Electron**: no command-typed surface at all; everything is `ipcRenderer.invoke('channel-name', ...args)` with no compile-time validation.
- **Wails**: Go-typed bindings via a manual generation step that the user has to remember to run.
- **Vite + a custom RPC layer**: bring-your-own-typing; the framework doesn't help.

Carbon's contribution is "the typed surface is *automatic* and *checked*." That's not a small feature — it's the difference between "plugin authors maintain types by hand" and "plugin authors don't think about types at all." Same shape as `cargo check` or `rustc`'s "the types are right by construction" promise, applied to the IPC layer.

## Open sub-questions

1. **What happens when a plugin's TOML has a command but the source doesn't have a matching `#[command]`?** Today: emit the command in TOML-only mode (args/reply both `unknown`), warn. Could also fail loudly. Probably the loud-fail is right but it's a usability question — does the plugin author want a TOML-first development flow ("I'll write the source later") or source-first ("the TOML is the artifact")?
2. **Should generated types include doc comments?** Rust's `///` comments on a `#[command]` function could become JSDoc `/** ... */` on the generated TS function. Slightly painful (markdown + escaping) but high developer-experience value. Defer to v1.x.
3. **Inline vs module-declaration form for the generated `.d.ts`.** We currently use `declare module "@plugins/<name>" { ... }`. An alternative is plain `.d.ts` with `export ...` and rely on path mapping to make it look like a module. Module declaration is more robust against `tsconfig.json` issues; plain export is simpler. Sticking with module declaration.
4. **Cross-plugin type sharing.** Plugin A returns a struct that plugin B also uses. Today each plugin's `.d.ts` re-declares the struct. Could deduplicate via a shared `@plugins/_shared.d.ts`. Adds complexity for marginal win; defer.
5. **What about non-command, non-event exports?** A plugin might want to expose a constant, an enum, or a static configuration. The TOML schema doesn't have a section for that today. We could add `[exports.<name>]` with a `type` field. Defer to v1.x; not blocking.
