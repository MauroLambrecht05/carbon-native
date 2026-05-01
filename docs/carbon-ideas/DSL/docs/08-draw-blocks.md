# Draw Blocks

`draw F() { ... }` lowers a fixed-vocabulary imperative body into a
Skia op-list. The op-list is a flat array of typed ops that the engine
issues in one paint pass per frame.

## Goals

1. **Zero per-primitive component overhead.** A 200-point chart should
   not allocate 200 `View` nodes.
2. **Composable.** A `draw` block may call another `draw` block; the
   child's ops splice into the parent's list under the same paint
   pass.
3. **Type-checked props.** The block is just a function; props flow
   normally.
4. **Batchable across siblings.** Two adjacent `<Sparkline />` blocks
   in the same `<View>` should issue one paint pass, not two.

## Op vocabulary

```
rect(x, y, w, h, opts?)
circle(x, y, r, opts?)
oval(x, y, w, h, opts?)
line(x1, y1, x2, y2, opts?)
arc(x, y, w, h, startDeg, sweepDeg, opts?)
path(build, opts?)
text(x, y, str, opts?)
image(x, y, handle, opts?)
clip(x, y, w, h)
unclip()           pop one clip from the clip stack
transform(matrix)  push 3x3 transform
push()             save the current transform/clip stack
pop()              restore
```

Plus calls to user-declared `draw` blocks (composition).

## The reserved vs user identifier rule

Inside a `draw` body, a call expression `name(args)` is rewritten to
`$.name(args)` if and only if:

1. `name` is in the reserved op set, AND
2. `name` does not resolve to a binding in any *enclosing* scope.

If a user shadows `rect` with their own helper, their helper wins.
This avoids "magic identifiers" — the rule is grep-able.

Calls to other `draw`-bound names are detected by checking whether
the resolved binding's path is a `LabeledStatement` whose label is
`draw`. If so, the call is rewritten to:

```ts
$.subdraw(<OtherDraw>, <args>)
```

The runtime's `subdraw` inlines the child's ops into the current op
list (no separate paint pass).

## Op-list encoding

Each op is encoded as a flat tuple in a `Uint32Array` for header +
ints, with strings/Float64Arrays in side tables. We chose flat
tuples over objects because:

- Allocating 1000 small objects per frame triggers GC pauses.
- The engine reads the array via FFI; a typed array maps directly to
  a C `*const u32` without serialisation.

Layout per op:

```
| u8 opcode | u8 flags | u16 reserved | <opcode-specific payload> |
```

Opcodes (subset):

```
0x01  RECT      x:f32 y:f32 w:f32 h:f32 paint-id:u32
0x02  CIRCLE    x:f32 y:f32 r:f32        paint-id:u32
0x03  OVAL      x:f32 y:f32 w:f32 h:f32 paint-id:u32
0x04  LINE      x1:f32 y1:f32 x2:f32 y2:f32 paint-id:u32
0x05  ARC       x:f32 y:f32 w:f32 h:f32 sd:f32 sw:f32 paint-id:u32
0x06  PATH      path-id:u32 paint-id:u32
0x07  TEXT      x:f32 y:f32 str-id:u32 text-id:u32
0x08  IMAGE     x:f32 y:f32 asset-handle:u32 w:f32 h:f32 alpha:f32
0x09  CLIP      x:f32 y:f32 w:f32 h:f32
0x0A  UNCLIP
0x0B  XFORM     m11:f32 m12:f32 m13:f32 m21:f32 m22:f32 m23:f32
0x0C  PUSH
0x0D  POP
0x10  SUBDRAW   list-id:u32
```

Paint, text style, and path data live in side tables (intern pools).
This keeps the op stream a stride of 32 bytes per op and lets the
engine memcpy it across the FFI boundary.

The `paint-id` is an index into a `Paint[]` table built up alongside
the op stream. `Paint` is:

```
{ fill: u32 (rgba), stroke: u32 (rgba), strokeWidth: f32, alpha: f32 }
```

Fonts and text content go through `text-id` / `str-id` similarly.

## Sibling batching

Two adjacent `draw` components rendered as siblings of the same
`<View>` should issue one paint pass. The runtime achieves this via
the `<View>`'s scene-graph node owning a single `DrawNode` child whose
op list is the concatenation of all siblings' op lists, computed
lazily on each paint pass.

Concretely:

1. Each `__drawList(build)` returns a `DrawList` value that's a
   reference, not the materialised op stream.
2. When mounted under a `<View>`, the `DrawList` registers with the
   parent's `DrawNode`. The `DrawNode` keeps an ordered list of
   `DrawList`s and rebuilds its op stream on each paint by iterating
   the children and appending their ops.
3. A child whose props change re-runs its `build` callback to produce
   the new ops.

This puts batching responsibility on the **runtime**, not the DSL.
The DSL's contribution is making each draw block produce a `DrawList`
in the first place, which is a tiny wrapper around a callback.

We considered batching at the DSL layer (have the plugin look at the
JSX template and find sibling `draw` components, merge them into one
`__drawList` at compile time). Rejected because:

- The siblings are often passed `props={...()}` from a signal — the
  build callback must re-run on each frame anyway.
- The runtime's parent-child link gives us batching for free at run
  time, including across re-renders.

## Per-component vs per-frame work

Inside `__drawList(build)`:

- The `build` callback is **invoked on every paint frame** the
  parent's `DrawNode` paints.
- Therefore inside a `draw` body, expensive computation should
  consider memoisation. The DSL doesn't auto-memoise.

The DSL's compile-time check rejects Solid signal *reads* inside a
`draw` body (DRW003) for exactly this reason: a signal read here would
silently be on the hot path. Users move signal reads to the parent
component and pass values as props.

## Diagnostics

| Code | When |
|---|---|
| DRW001 | JSX inside the body |
| DRW002 | `await` inside the body |
| DRW003 | call to a known Solid / Char signal accessor |
| DRW004 | call to an identifier that's neither a known op nor a user-declared `draw` block |

DRW003's recognition is name-based: a binding whose initialiser is
`createSignal(...)`'s first tuple slot. The plugin walks scope to find
the `VariableDeclarator` that introduced the name.

## Why a fixed vocabulary?

We considered an open vocabulary where any function call inside `draw`
becomes an op. Rejected because:

1. Without a fixed set we can't statically validate; arbitrary
   `foo(...)` could be anything.
2. The op-stream encoder needs to know each op's argument layout to
   pack into the typed array; an open set requires a runtime
   reflection layer that costs perf per op.
3. A closed vocabulary forces the DSL to evolve deliberately — each
   new op gets reviewed against the encoder layout.

The escape hatch is composition: declare a `draw` block of your own
that wraps a sequence of primitive ops.
