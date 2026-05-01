# Codegen from manifests (`plugin.toml` → `.d.ts`)

This is the one piece of "AI-relevant" tooling that lives in the first-party path, and it lives there for reasons that have nothing to do with AI. It's a build-pipeline feature whose primary user is `tsserver` — the TypeScript language service — and whose primary visible effect is "your editor knows what `native fn fooBar = my-plugin.foo_bar` accepts and returns." The AI angle is a secondary, very large, mostly free benefit.

The work itself is not described in detail here. It lives in `05-build-pipeline/type-generation.md`, which is a build-pipeline initiative. This file exists in the AI-and-tooling epic to make the AI angle on that work explicit, so that when someone asks "what AI tooling does the framework actually ship?", we can point at this and say: this, plus stable DSL, plus good docs. That's the substrate.

## What the work is, briefly

A plugin author writes `plugin.toml`. It looks roughly like:

```toml
[plugin]
name = "carbon-clipboard"
abi_version = "1.0"

[[commands]]
name = "read_text"
returns = "string"

[[commands]]
name = "write_text"
args = [{ name = "text", type = "string" }]
returns = "void"

[[commands]]
name = "read_image"
returns = { kind = "buffer", encoding = "png" }
```

When the developer runs `carbon types` (or, in dev mode, when `carbon dev`'s file watcher notices the manifest changing), the build pipeline reads every plugin's `plugin.toml`, walks the command list, and emits a barrel TypeScript declaration file at a known path — `node_modules/.carbon/native.d.ts` is the current strawman, though the location is a build-pipeline detail. The contents look like:

```typescript
declare module "carbon:plugins/carbon-clipboard" {
  export function read_text(): Promise<string>;
  export function write_text(text: string): Promise<void>;
  export function read_image(): Promise<Uint8Array>;
}
```

Plus the matching capability declarations, plus the JSDoc tags that link back to the manifest source location, plus whatever the structured-types story in `06-dsl/` decides about complex argument shapes.

This file isn't about that mechanism. It's about *why this work, which looks like quiet build-pipeline plumbing, is also the entire AI strategy.*

## Why it matters more than it looks

Without typed declarations, an LLM looking at a carbon-native codebase sees:

```tsx
native fn read_text = clipboard.read_text;

function App() {
  return <Button onClick={async () => {
    const text = await read_text();
    // ...
  }} />;
}
```

The LLM has to *guess* what `read_text` returns. It will probably guess `Promise<string>`, because the function is named `read_text` and clipboard reads are usually strings. That's a good guess. But "good guess" is a different mode of operation from "knows." When the LLM is wrong — and it will be, on the third or fourth less-obvious plugin command — the code compiles, runs, and produces a runtime error six steps later. The developer pays the bug-hunting cost. The LLM never finds out it was wrong, so it doesn't get better at the next instance.

With typed declarations from `plugin.toml`, the same code looks the same to the human, but the LLM looking at it has access to the `.d.ts` file. It sees:

```typescript
export function read_text(): Promise<string>;
```

It knows. Not "guesses" — knows. The same mechanism that makes `tsserver` show the correct hover tooltip makes the LLM produce correct code. Cursor's context window includes the `.d.ts` files in the project. Copilot's project-aware mode includes them. Continue does. Every coding assistant of the current generation operates on TypeScript declarations as its primary source of truth about library shapes.

The cost of getting this wrong is that LLM-generated code against carbon-native is *probabilistically buggy* — buggy at a rate proportional to how unusual the plugin's command shape is. The cost of getting it right is that LLM-generated code against carbon-native is *as accurate as the underlying model* — there's no framework-imposed accuracy ceiling.

That's why a build-pipeline feature is also the AI strategy.

## Where it actually lives in the roadmap

The implementation lives in **`05-build-pipeline/type-generation.md`**. The `plugin.toml` schema lives in **`03-plugin-system/manifest-schema.md`**. The `tsserver` plugin that surfaces these declarations to the editor lives in **`10-devtools-and-testing/tsserver-plugin.md`**. The capability-codegen aspect (where `@needs` declarations are also surfaced as types) lives in **`04-security-and-capabilities/capability-codegen.md`**.

This file in the AI-and-tooling epic is just a pointer that says: yes, all four of those are also AI work, in the sense that they collectively determine how good the framework is as a target for LLM-assisted development. None of them was conceived as AI work. All of them happen to be AI work.

The deliberate framing: **we don't have an "AI codegen" feature; we have a typed plugin surface, and the typed plugin surface is what makes AI codegen against the framework work well.** Same artifact, different framing for different audiences.

## What's already there, what's missing

What exists today:

- The `plugin.toml` format is settled enough that the four reference plugins (`carbon-clipboard`, `carbon-image`, `carbon-audio`, `carbon-fast-math`) all have one.
- The TOML parser in the build pipeline reads the file at build time for capability collection.
- A scratch implementation of the `.d.ts` emitter exists but isn't wired into the build pipeline.
- The `tsserver` plugin design is documented in `10-devtools-and-testing/` but not implemented.

What's missing:

- The actual emission step in `carbon build` and `carbon dev`. Today the developer has to write the declarations by hand, which they don't, which means most apps have `any`-typed plugin calls.
- The `tsserver` plugin that watches the generated `.d.ts` and integrates with the language server's "go to definition" so jumping from a `native fn` declaration jumps to the `plugin.toml` source.
- The published JSON-schema for `plugin.toml` (so that LLMs operating on plugin authoring — not just app authoring — also have a typed substrate).

That's the work. It's not ambiguous, it's not exploratory, it's plumbing. The reason it's in this epic at all is that *until it ships, the framework's LLM-friendliness pitch is theoretical.*

## The "AI-relevant but not AI" framing

A useful way to think about this kind of work: imagine the framework had to ship in a world where AI coding tools didn't exist. Would `plugin.toml → .d.ts` codegen still be on the roadmap?

Yes. It would, because `tsserver` autocomplete is a baseline expectation in 2026. The fact that AI coding tools also benefit is downstream of the same property — typed surfaces — that humans also benefit from.

This is an important test for this whole epic. The features that survive are the ones that would be on the roadmap *anyway* and happen to also be AI-strategic. The features that get cut are the ones that are only on the roadmap *because* of AI hype. `plugin.toml → .d.ts` passes the test. "Carbon AI scaffolder" fails it. "Visual editor with AI codegen integration" fails it loudly.

So the framing for this work, when explained to anyone outside the team, is:

> We ship typed declarations from plugin manifests, because every TypeScript framework does. As a side effect, LLM-assisted coding against carbon-native is more accurate than against frameworks where the plugin surface is untyped. We didn't build it as an AI feature, but it is the framework's AI strategy.

That sentence is approximately the entire content of this epic.

## Comparable projects

Worth noting where other frameworks are on the equivalent question:

- **Tauri**: ships generated TypeScript bindings for the JS-callable Rust commands via `tauri-bindgen` (experimental in v1, more solid in v2). The same shape: manifest → `.d.ts`. The `.cursorrules` file in the Tauri repo, contributed by community, leverages this. Tauri did not market it as an AI feature.
- **Electron**: doesn't have a typed manifest layer for native modules; the `electron` API itself is typed, but custom native code (via `node-addon-api`, etc.) requires hand-written declarations. The framework's AI-friendliness is correspondingly worse — LLM output against Electron's custom-native surface is regularly wrong.
- **React Native**: TurboModules has a codegen step (`react-native-codegen`) that emits both the TypeScript declarations and the C++ glue from a single source. Same shape, more elaborate execution. React Native learned this lesson the hard way after years of `any`-typed bridge calls.
- **Slint**: declarative-language-first, so the typed surface comes from the `.slint` compiler. Different shape — the *whole UI* is the declared surface — but same underlying property: a structured, machine-readable surface that tools can analyze.

The pattern across the field: every framework that has a "native code or plugin layer" eventually ships a manifest-to-types codegen pipeline. The frameworks that ship it early have happier developers (and, accidentally, better AI tooling). The frameworks that ship it late have a long tail of "untyped legacy plugin" pain.

We are choosing to ship it early. That's the entire AI-tooling commitment for v1.

## What this is not

Worth being clear about what this work is not, so that nobody confuses it with adjacent things:

- **It is not a code generator that writes app code from natural language.** It generates type declarations from a TOML file. There is no LLM in the pipeline.
- **It is not a "schema-constrained AI codegen" pipeline.** That's `rejected-ai-features.md` territory — feeding the manifest to an LLM as a JSON-schema constraint to prevent hallucinated commands. We don't do that. We just emit the types and let downstream LLM tools do whatever they want with them.
- **It is not a visual editor.** The visual-editor question is separate — see `visual-editor-question.md`.
- **It is not a "smart" tool.** It's deterministic, rule-based, and produces the same output for the same input every time. If a developer regenerates types and the output diff is non-trivial, that's a bug, not a feature.

This conservatism is the point. The build pipeline is a place where determinism matters more than cleverness. The emitted `.d.ts` is checked into version control by some teams, ignored and regenerated by others; both should work, and both require the codegen to be deterministic.

## Effort estimate

Counted as a build-pipeline initiative (`05-build-pipeline/type-generation.md` is where the actual estimate lives), the work is **medium**: about 3–4 weeks for a single contributor to ship the emitter, wire it into `carbon build` and `carbon dev`, write the `tsserver` plugin that picks up the generated types, and document the workflow.

Counted as an AI initiative, it's *zero weeks of additional work* — the AI benefit is free once the build-pipeline work ships. That's the whole reason this approach is preferable to "ship an AI feature": we get the AI win as a derivative of work we'd be doing anyway, with no incremental engineering cost, no incremental ML cost, no incremental product-management cost.

## Open sub-questions

1. **Where do the generated types live on disk?** `node_modules/.carbon/native.d.ts` is the current proposal but contentious — some teams gitignore `node_modules`, others vendor it. Depends on whether this is a "build artifact" (gitignore, regenerate) or a "source artifact" (commit, review the diff). Both are defensible. Decision belongs in `05-build-pipeline/type-generation.md`.
2. **Does the codegen emit a JSON-schema for `plugin.toml` itself?** Useful for VS Code's TOML extension to validate plugin manifests as the author edits them. Cheap to ship; lives in the schema-definition file; the answer is probably yes. Decision belongs in `03-plugin-system/manifest-schema.md`.
3. **What gets emitted for complex argument shapes** — buffers, timestamps, enums, optional fields, error variants? The `plugin.toml` schema needs a type system rich enough to model these. Whatever it is, the codegen has to produce TypeScript that captures it without lying. This is the meatiest design question and it lives in `03-plugin-system/manifest-schema.md`, not here.
4. **Do we publish a similar codegen target for non-TypeScript app authors?** If someone (in an unlikely future) writes a carbon-native app in a different scripting language, do they get equivalent typed bindings? Probably yes, but it's a non-issue until that future shows up. Defer until then.
5. **Should the codegen also emit the capability lockfile entries** for each `native fn`? Today capability codegen and type codegen are separate passes. They could be unified. Marginal benefit, real refactor. Defer to the build-pipeline epic.
