# DSL Evolution

New constructs added in v2. All preserve the v1 rule: no parser fork, no new keywords, only labelled statements / decorators / `using` / tagged calls. Each addition has a motivating goal — none added for elegance alone.

## 2.1 Stream operators on `native signal`

**Goal.** A high-frequency signal (mouse position, audio meter, sysinfo at 1 kHz) becomes a frame-coalesced derivative without an effect-and-memo dance.

**What ships.**

```ts
native signal cpu = sysinfo::cpu;
const smoothed = cpu |> throttle(16) |> ema(0.3);
const isSpiking = cpu |> window(60) |> map(w => w.max() > 0.9);
```

Operators (`throttle`, `debounce`, `ema`, `window`, `map`, `filter`, `distinct`, `pairwise`, `sample`) are pure functions on `Signal<T>` returning `Signal<U>`. The Babel plugin recognises the pipe form (TC39 hack-style `|>`) and lowers to a single derive node with the operator graph compiled in. No intermediate signals allocated.

**Why now.** v1 had a single primitive (`native signal`) that crossed the FFI on every update. The scheduler exists; the operator surface is a thin layer over it.

**Risks.** Operator-graph fusion bugs cause stale derivatives. Mitigation: snapshot tests in `__fixtures__` per operator pair.

**Effort.** M.

## 2.2 Transactional `using` blocks

**Goal.** A multi-step plugin operation either commits all its handles or releases none.

**What ships.**

```ts
using tx = db.transaction() {
  using row = tx.insert(...);
  using attachment = fs.create(row.path);
  await attachment.write(buf);
}  // commits on normal exit, rolls back on throw
```

The `using <name> = <expr>() { <block> }` form (legal as a labelled-statement + block, lowered by Babel) compiles to TC39 explicit-resource-management with a `Symbol.dispose` that calls `commit()` on success and `rollback()` on failure. The host plugin opts in by declaring the type as `Transactional` in `plugin.toml`.

**Why now.** v1 has plain `using` for single-handle cleanup. Transactions need the same ergonomics; the plugin surface is now mature enough to declare the contract.

**Risks.** Nested transactions confuse the dispose stack. Mitigation: the spec disallows nesting on the same handle type; Babel reports it as a compile error.

**Effort.** S for the syntax, M including the plugin-side trait additions.

## 2.3 Finer-grained `effect` lifecycle scopes

**Goal.** An effect that only matters during a gesture, animation, or single frame doesn't survive its parent component.

**What ships.**

Three new scope binders in Char, exposed via the existing DSL's `effect` form:

```ts
effect.frame(() => { ... });          // runs once next frame, then disposes
effect.gesture(g, () => { ... });     // lives until gesture ends
effect.animation(a, () => { ... });   // lives until animation completes/cancels
effect.layout(() => { ... });         // see 1.3
effect.paint(() => { ... });          // see 1.3
```

Babel lowers `effect.frame { ... }` (labelled) to `effect_frame(() => { ... })`. The scheduler manages the disposal; component cleanup is unchanged.

**Why now.** v1 framework README explicitly listed "per-frame, per-pass, per-component scopes" as a Char goal. v2 ships them.

**Risks.** Leaks if a gesture/animation never completes. Mitigation: timeout enforcement (default 30s); diagnostic warning on aged scopes.

**Effort.** M.

## 2.4 Structural pattern matching on draw nodes

**Goal.** A `draw` block can dispatch on the *kind* of a node from a layout query without manual tag dispatch.

**What ships.**

```ts
draw inspectorOverlay({ node }) {
  match (node) {
    Rect{x, y, w, h}:    rect({ x, y, w, h, stroke: "red" });
    Text{x, y, content}: rect({ x, y: y - 10, w: content.length * 8, h: 20, stroke: "blue" });
    Path{d}:             path({ d, stroke: "green" });
    _:                   /* skip */;
  }
}
```

`match` here is the TC39 stage-1 proposal *or*, until it lands, a tagged-call form (`match(node)({ Rect: ... })`) — Babel rewrites both into a switch on `node.kind` with destructuring. Type-narrowed via TS template-literal types on the kind tag.

**Why now.** Inspector tooling (devtools v2) is the primary consumer; without `match`, every devtools-style overlay reimplements dispatch.

**Risks.** Diverging from a future TC39 syntax. Mitigation: implementation is behind a flag; the labelled-call form is permanent, the keyword form is a forward-compat shim.

**Effort.** M.

## 2.5 Type-level capability arithmetic

**Goal.** A function's required permissions are inferable from its body, not declared.

**What ships.**

The `@needs(...)` decorator gains type-level brethren:

```ts
type Caps<T> = T extends (...args: any[]) => infer R
  ? R extends Promise<any> ? CapsOf<R> : never
  : never;

function readUserConfig() {
  // body calls fs.read with capability "fs:read:home"
}
// inferred type: () => Promise<Result> & Needs<"fs:read:home">
```

`Needs<...>` is a phantom type emitted by the Babel pass when it sees `native fn` calls. Composing functions composes their `Needs` via intersection. A top-level `@needs("fs:read:home")` is checked against the inferred set — under-declaration is a compile error, over-declaration a warning.

**Why now.** v1's `@needs` is a manual annotation. The collector already walks the call graph to build `carbon.permissions.lock`; v2 surfaces that information into the type system.

**Risks.** Permission arithmetic in TS types is verbose at the IDE level. Mitigation: most users see `@needs` as before; the type-level set is computed in a `.d.ts` sidecar.

**Effort.** L.

## 2.6 Summary of new constructs

| Construct | Lowers to | Goal in one sentence |
|---|---|---|
| `signal \|> op \|> op` | fused derive node | High-frequency signals without effect spaghetti. |
| `using x = tx() { ... }` | dispose-with-commit | Multi-step plugin ops are atomic. |
| `effect.frame/gesture/animation/layout/paint` | scoped scheduler hook | Lifetime matches intent. |
| `match (node) { ... }` | switch + destructure | Walk scene-graph nodes safely. |
| Type-level `Caps<T>` | phantom intersection types | Permissions verified at the type level. |
