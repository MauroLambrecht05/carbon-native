# 08 — AI and Tooling

## A. AI ergonomics from a small structured DSL

**Problem.** General-purpose JS/TS is a bad surface for AI codegen
because it offers infinite ways to express any feature. Carbon's DSL is
the opposite: a tiny set of constructs (`native fn`, `native signal`,
`draw`, `on`, `@needs`, `using`, `worker fn`, `asset`) with precise
semantics, each backed by a manifest. That tractability is a strategic
asset — the same property that makes the DSL useful for type-checking
makes it useful for code generation, mutation, and round-tripping.

**Prior art.**
- *Copilot / Cursor* on TS — strong but imprecise; produces code that
  type-checks and is sometimes wrong about library semantics.
- *Solid playground / Babel REPL* — humans round-trip JSX through
  compilers; nothing AI-specific.
- *Figma → code* tools (Anima, Locofy, Builder.io) — visual to code,
  one-way, lossy.
- *Penpot Plugin API* — design tool API designed for round-trip.
- *Storybook controls* — manual, not AI.

## B. Codegen of `native fn` from `plugin.toml` prompts

**Problem.** A plugin author writes `plugin.toml` describing commands,
arg types, return types. From this, the user app's `.tsx` files
declare `native fn ping = my-plugin.ping`. The author often has to
write 20 of these by hand.

**Options.**
1. *Build-time codegen of a barrel module.* `pnpm carbon types` reads
   every plugin's manifest and emits `src/generated/native.ts` with
   one declaration per command. Boring, reliable; users still write
   the per-call sites.
2. *AI-assisted scaffolding.* From a natural-language prompt
   ("connect my app to the filesystem plugin, list files in the
   downloads folder, render them in a list"), an AI emits the `native
   fn`s, the `@needs`, and the component. Demoable, valuable for
   onboarding.
3. *Schema-constrained generation.* Use the plugin manifest as a
   formal grammar: any output is constrained to valid `native fn`
   forms. Eliminates a class of LLM mistakes.

**Recommendation.** All three, layered. Option 1 is table stakes —
ship now. Option 3 is the right way to do option 2 — feed the schema
as a JSON-schema-style constraint to the model.

**Effort.** Option 1: S. Option 3: M (depends on AI vendor stability).

## C. Scene-graph round-trip with design tools

**Problem.** Designers work in Figma/Penpot; engineers work in
`.tsx`/`draw {}`. Today the round-trip is one-way and lossy.

**Options.**
1. *Export-only.* Plugin in Figma reads the design, writes Char
   components. One-way; designs drift from code.
2. *Import + export.* Carbon has a CLI that reads Char components and
   produces a Figma file (via the Figma REST API or a Penpot file).
   Two-way but bounded — generated code can re-emit a "design view";
   manual edits in the design tool can be applied back as a diff.
3. *Live link.* The engine exposes the live scene-graph over a
   protocol; design tool listens; bi-directional edits apply in real
   time. Most powerful; biggest investment.

**Recommendation.** Option 2 as the next step after a desktop runtime
is real. The DSL's small surface makes the round-trip tractable;
`draw {}` blocks especially so because they map directly to vector
primitives that design tools speak natively.

**Effort.** Option 2: L.

## D. Visual editor for `draw` blocks

**Problem.** A `draw {}` block is a sequence of vector ops with
parameters. Editing it as text is fine for engineers; for designers
and for fast iteration, a WYSIWYG node editor would be a fit.

**Prior art.**
- *Cables.gl, TouchDesigner* — node graphs for visual programming.
- *Rive* — vector animation editor that emits a runtime format.
- *Lottie* — designer-authored, runtime-played.
- *Framer* canvas — designer-friendly but proprietary.

**Options.**
1. *In-IDE inspector.* VS Code extension shows a panel rendering the
   current `draw` block; clicking an op highlights it in code; drag
   handles in the panel emit text edits.
2. *Standalone editor that emits/reads `.draw` files.* Separate file
   format; engineers `import` it from `.tsx`. Decouples concerns;
   adds a file format.
3. *Round-trip with Figma*, see C.

**Recommendation.** Option 1 first. The DSL is text; keeping the
canonical form text and adding a viewer that round-trips edits is the
lowest-risk path. Avoid a separate file format.

**Effort.** Option 1: M.

## E. AI in the development loop more broadly

**Speculative but worth listing.**
- *`@needs` suggestion.* Watch the developer's edits; if they call an
  FS API, suggest the matching `@needs`. Eliminates one class of
  build errors before the build runs.
- *`draw {}` from screenshot.* Paste an image; AI produces a draw
  block approximating it. Schema-constrained generation again.
- *Plugin scaffolder.* From a one-line prompt ("a markdown plugin
  that reads files and emits HTML"), produce a `plugin.toml`, a Rust
  skeleton, and the matching `native fn` declarations.
- *Test scaffolder.* Each `native fn` declaration is a typed surface
  — generate property-based tests automatically.

**Cross-cutting recommendation.** Treat the DSL's manifest files
(`plugin.toml`, `permissions.json`, `carbon.config.ts`) as the AI
contract surface. Anything an AI emits should reference these; anything
it changes should produce a diff in these. Treat freeform code
generation as a fallback, not the primary mode.

**Effort.** S to L per item; the strategic investment is keeping the
DSL's metadata layer rich and stable, which is mostly free if done
early.

## F. Tooling baseline (non-AI)

Worth listing because AI features are pointless without these.

- *LSP server* for the DSL constructs (hover on a `native fn`, jump
  to the `plugin.toml` definition). M.
- *DevTools panel* showing the reactive graph and per-frame
  scheduling. M.
- *Plugin profiler* showing FFI calls per frame, batched vs not. S.
- *Capability tracer* — which calls hit which capabilities, with
  source locations. S.
- *Hot reload status indicator* — was state preserved or torn down?
  S.

These are the same tools every successful framework ends up shipping
(React DevTools, Solid DevTools, Flutter DevTools, Tauri Inspector).
Investing early sets the dev experience baseline.
