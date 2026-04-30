# Type Generation

The DSL is type-driven: `native fn`, `native signal`, and `on` all rely
on TypeScript declarations generated from each plugin's `plugin.toml`
plus its source annotations. This file describes the generator
pipeline, the emitted `.d.ts` shape, and how the DSL plugin and `tsc`
agree on where to find them.

## Pipeline

```
plugins/<name>/
  ├─ plugin.toml             ← [commands] / [events] / [permissions] / [config.schema]
  └─ src/lib.{rs,zig}        ← #[command] / @command annotations
            │
            │  carbon plugin sync
            ▼
  .carbon/types/plugins/<name>.d.ts
            │
            │  via tsconfig "types" entry
            ▼
  TypeScript checker + DSL plugin's type lookup
```

`carbon plugin sync` is a CLI command, not a part of the DSL plugin.
The DSL plugin only **reads** the generated `.d.ts` (plus the parsed
TOML for runtime-side validation that doesn't need TypeScript).

## Why generate `.d.ts` rather than infer from TOML at compile time?

We considered three options:

1. **Pure TOML, no `.d.ts`.** The DSL plugin reads `plugin.toml` itself
   and synthesises types in the lowered code. Rejected: TS doesn't
   know the types unless we emit them; IDE go-to-definition wouldn't
   work.
2. **Pure source-driven (`.rs` / `.zig` reflection without TOML).**
   Cleanest but requires running rustc/zigc just to extract types.
   Adds 5–30 s to first-run build time.
3. **Hybrid: TOML for command/event names, source for arg/return
   shapes, emit a `.d.ts` once.** Chosen. TOML is fast to parse;
   source extraction is amortised by `carbon plugin sync` running only
   when `plugin.toml` or annotated source files change.

## Source extraction

For Rust plugins:

- Walk `src/**/*.rs` with `syn`.
- Find every `#[command]`-annotated `pub fn`.
- Read the function signature: arg types and return type.
- Translate Rust types to TypeScript via a fixed map:

  | Rust | TypeScript |
  |---|---|
  | `String`, `&str` | `string` |
  | `i32` / `u32` / `i64`-as-number / `f32` / `f64` | `number` |
  | `i64` / `u64` | `bigint` |
  | `bool` | `boolean` |
  | `Vec<T>` | `T[]` |
  | `Option<T>` | `T \| null` |
  | `HashMap<K, V>` | `Record<K, V>` |
  | `serde::Serialize` struct | `interface { ... }` (recursive) |
  | `Result<T, E>` | `T` (errors travel through the IPC envelope, not the type) |

- Top-level `enum` with `serde(tag = "type")` becomes a discriminated
  union.

For Zig plugins: equivalent mapping using `std.builtin.Type` reflection
emitted by a Zig build-script step.

Anything the mapper can't handle (lifetimes, generics that aren't
`Vec`/`Option`/`HashMap`, custom `Serialize` impls) emits `unknown`
with a warning, so the user can manually annotate the type in
`plugin.toml`'s `[commands.<name>.types]` override section.

## Emitted shape

`.carbon/types/plugins/<name>.d.ts`:

```ts
declare module "@carbon/types/plugins/my-plugin" {
  export interface Commands {
    ping: { args: Record<string, never>; reply: { message: string; calls: number } };
    echo: {
      args: { message: string };
      reply: { greeting: string; message: string; length: number };
    };
  }

  export interface Events {
    ready: { plugin: string; version: string };
  }

  export interface Config {
    greeting: string;
  }

  export const permissions: readonly ["plugin:my-plugin"];

  /** Wire-format channel name prefix. Used by the DSL runtime only. */
  export const channel: "my-plugin";
}
```

Why a *module declaration* rather than ambient types?

- It scopes the names to a synthetic import path (`@carbon/types/plugins/my-plugin`)
  the DSL's lowered code can use.
- It avoids polluting the global namespace with `Commands`, `Events`,
  etc., which would clash across plugins.

## How `tsc` finds them

The Carbon CLI writes a `tsconfig.json` extension into the user
project:

```jsonc
{
  "compilerOptions": {
    "paths": {
      "@carbon/types/plugins/*": [".carbon/types/plugins/*"]
    },
    "types": ["@carbon/types/global"]
  },
  "include": [".carbon/types/**/*.d.ts", "src/**/*"]
}
```

The DSL plugin imports `@carbon/types/plugins/<name>` for type position
only — i.e. `import type` — so the runtime bundle never contains a real
import.

## How `native fn` resolves types

When the DSL lowers

```tsx
native fn echo = my-plugin.echo;
```

it emits:

```ts
import type { Commands } from "@carbon/types/plugins/my-plugin";
import { __invokeTyped } from "@carbon/dsl-runtime";

const echo = __invokeTyped<Commands["echo"]["args"], Commands["echo"]["reply"]>(
  "my-plugin::echo",
);
```

`tsc` resolves `Commands["echo"]["args"]` through the path-mapped
`.d.ts`. If the user calls `echo(...)` with a wrong argument type, the
error surfaces as a normal TS error at the call site.

The DSL plugin itself **does not** consult these `.d.ts` files for
correctness checking — it relies on `tsc` for that. The plugin only
checks names against `plugin.toml` (command exists, event exists). Any
mismatch between the `.d.ts` and the user's call is reported by `tsc`.

## How `native signal` resolves the payload type

The DSL emits:

```ts
import type { Events } from "@carbon/types/plugins/sysinfo";
import { nativeSignal } from "@carbon/runtime";

const cpu = nativeSignal<Events["cpu_usage"]>("sysinfo::cpu_usage", 0);
```

For the initial-value sentinel (the `0` above), the DSL plugin reads
the *parsed TOML*, looks at the `[events.<name>]` table for an
optional `initial` field, and falls back to a type-derived default
(see `01-syntax.md` §default-value selection).

To pick the type-derived default the plugin:

1. Reads the TS string for the payload type from the generated `.d.ts`
   (via a tiny `.d.ts` lexer in `manifest.ts` — we need just enough to
   recognise primitive types and arrays).
2. Maps to the table:

   ```
   "number" → 0,    "string" → "",    "boolean" → false,
   "bigint" → 0n,   "T[]"    → [],    other    → null
   ```

3. If the type is `null`-defaulted, also widens the signal type to
   `T | null` in the lowered output.

## When does it run?

| Event | Action |
|---|---|
| `carbon dev` start | run `plugin sync` once per plugin, watch `plugin.toml` and annotated sources |
| `plugin.toml` changes | regenerate that plugin's `.d.ts`; tsc + DSL plugin re-pick-up |
| `carbon build` | run `plugin sync --check` (fails on stale types), then build |
| pre-commit hook | `carbon plugin sync --check` to refuse commits with stale types |

## Schema validation for `[config]`

The same generator emits the `Config` interface from `plugin.toml`'s
`[config.schema]` table. The host validates user-supplied config
values against the schema before passing them to `init()`. The DSL
plugin doesn't get involved — config doesn't appear in app source.
