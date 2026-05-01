# 05 — JS Engine and Bytecode

## QuickJS in three paragraphs

QuickJS is Fabrice Bellard's JavaScript engine: a single-file C
implementation that supports ES2023, modules, async/await, weakref,
and proxies in roughly 250KB of compiled code. It is **interpreter-
only**. It compiles JS source to a custom bytecode and walks that
bytecode in a giant computed-goto switch. There is no JIT, no inline
caching, no hidden classes.

Performance posture: ~5–20× slower than V8 on number-heavy
microbenchmarks; ~2–5× slower on string and DOM-shaped code; comparable
on glue code where the JS time is dominated by foreign calls. Memory
footprint is tiny: a fresh runtime is ~100KB of heap; per-window
overhead is minimal.

The crucial property for Carbon: **bytecode is fast to load.** A
pre-compiled bytecode blob is essentially a serialized AST + atom
table; loading it is a single allocate-and-fixup pass. Compared to
parsing JS source from cold, this is 10–50× faster. Because Carbon
already has a Babel build pass, compiling to bytecode at build time
is free.

## NaN-boxing and value representation

QuickJS represents all values in **64-bit slots, NaN-boxed**:

- Doubles are stored as their bit pattern, except NaN.
- Integers, booleans, undefined, null, object pointers, string pointers
  share the NaN range with a tag in the high bits.

This means:

- A JS value is one register-sized load.
- A small integer is just a NaN-boxed `i32`. No allocation.
- A double can round-trip without conversion.
- Pointer types are tagged; before dereferencing the GC needs to mask.

Compare to V8's "Smi" tagging (low bit = 0 ⇒ pointer; low bit = 1 ⇒
small int). Different approach, similar result.

Implications for Carbon:

- **Pass small integers freely across the JS↔Rust bridge.** They
  cost nothing.
- **Avoid creating boxed numbers** (`new Number(x)`); always use raw
  doubles or ints. Linting can catch the few places this leaks.
- **String creation is allocation-heavy.** Every `s + "foo"` allocates.
  Use template literals (compile to a single concat) and reuse buffers
  on the Rust side.

## Reference counting and the cycle collector

QuickJS uses **reference counting** for object lifetime. Every value
copy increments a counter; every drop decrements. When a counter hits
zero, the object is freed immediately.

The downsides of pure refcounting:

1. **Cycles aren't collected.** A → B → A keeps both alive forever.
2. **Refcount churn.** Hot loops that pass an object as an argument
   inc/dec on every call.
3. **Worst-case freeing.** Dropping the head of a long list triggers
   a cascade of refcount decrements; this is unbounded latency.

QuickJS handles cycles with a **mark-and-sweep cycle collector** that
runs when the heap doubles since the last collection. This is the
big stutter risk: a 50MB JS heap that sweeps in 15ms drops a frame.

**Tuning:**

- `JS_SetGCThreshold(rt, threshold)` — set a fixed trigger heap size.
  Avoid the "double" doubling. Trigger more often, smaller pauses.
- `JS_RunGC(rt)` — run GC explicitly during idle. Carbon's scheduler
  has a notion of idle frames; call GC there, not during animation.
- `JS_SetMemoryLimit(rt, limit)` — hard cap; OOM rather than thrash.

Carbon's hot-path discipline:

- Don't create cycles in JS where a Rust handle would do. The DSL's
  `using` keyword maps to Rust `Arc`s — those don't count toward
  QuickJS GC.
- Don't allocate inside event handlers if you can avoid it (allocate
  once, mutate in place).
- The scheduler should call `JS_RunGC` at the end of each idle
  frame, not just rely on the heap-double trigger.

## Inline caches — the thing QuickJS doesn't have

Modern JITs (V8, JSC, SpiderMonkey) speed up property access via
**inline caches**: at each `obj.field` site, the engine remembers the
shape (hidden class) of the last object seen and the offset of the
field. Subsequent accesses with the same shape are O(1).

QuickJS has **no IC**. Every `obj.field` is a hash table lookup.
Cost: ~30–60ns for a property miss, ~10–20ns for a hit — vs ~3–5ns
in V8 with a warm IC.

What this means for Carbon code:

- **Property access is more expensive than you think.** Don't
  over-engineer with deeply nested option objects; keep state flat.
- **Class-style code is fine.** QuickJS treats `class` as syntactic
  sugar for prototypal property lookup. The shape doesn't help.
- **Local variables are cheap.** Pull `obj.field` into a local before
  a hot loop.
- **Maps and Sets are O(1) and avoid the hashtable inside objects.**
  But values still go through the same tagged-value path.

This is a real argument for a future swap to Hermes (which has ICs and
also targets bytecode-first usage; see comparison below).

## TypedArray and SharedArrayBuffer

For numerical data passed between JS and Rust, `TypedArray` is the
right answer:

- Storage is a single `ArrayBuffer` — one allocation, one underlying
  pointer.
- Element access is a typed load from a flat buffer; no per-element
  boxing.
- The buffer can be shared with Rust via the C API: get the pointer,
  use it directly, no copy.

`SharedArrayBuffer` is the same shape but legal across JS realms /
workers. Carbon's worker model is single-realm-per-app today, but
when workers materialize, SharedArrayBuffer is the way to share
state without structured-clone copies.

For Carbon's hot path:

- **Plugin RPC payloads** that are bulk-numeric (point clouds,
  audio, color buffers): TypedArray.
- **Asset bytes** read from the bundle: TypedArray over a Rust slice.
- **Per-frame uniform data** (transforms, theme colors): a single
  TypedArray updated in place per frame.

The Rust `rquickjs::TypedArray` lets you do this safely. Use it.

## Bridge call cost

A call from JS into Rust ("native fn") in rQuickJS goes:

1. Argument validation (rquickjs converts JS values to Rust types).
2. Context entry (drop GC reads, may take a lock).
3. Invocation of the Rust function.
4. Return value conversion.
5. Context exit.

Steady-state cost on a warm cache: **~150–500ns** per call for trivial
arguments. With argument conversion, structured types, or large
strings: 1–10µs.

This is **enormously more than a function call within Rust** (~3 cycles
≈ 1ns). It is also more than a function call within JS (~10–30ns).
Therefore:

- **Batch.** Roadmap 01.C already plans for this. Calling `fs.read`
  100 times in a loop = 100 bridge crossings. Calling it once with a
  batch of paths = 1 crossing. Even a ~100ns bridge cost makes the
  difference between 15µs and 100ms over a 1k-call loop.
- **Cache results in JS.** Don't re-cross the bridge for invariants.
- **Push hot loops to Rust.** If a transform is run on every element
  of a collection, write the whole loop in Rust and pass the result
  back as a TypedArray.

For the DSL:

- `native fn` already produces a typed wrapper. The wrapper should
  take a `--batch` form for arrays.
- `worker fn` already does this naturally — it's a sequencer of
  native calls.

## Realm reuse

A QuickJS **runtime** is the heap. A QuickJS **context** is a
realm — globals, prototypes, intrinsics. You can have many contexts
sharing one runtime; values cannot cross contexts.

For Carbon:

- **One runtime per process.** Always.
- **One context per app realm.** Multi-window apps where windows
  share JS state: one context, multiple bound surfaces.
- **One context per window if windows must be isolated** (e.g., the
  user opens an "untrusted" window). Cost: ~3MB heap per context plus
  3–8ms init.
- **Never** create a context per call or per page. The cost is real.

## AOT bytecode loading

The DSL builds a bundle, the bundle is JS source today. The proposal:

1. After bundling, run `qjsc -c -e bundle.js -o bundle.qbc` to compile
   to bytecode.
2. At runtime, mmap `bundle.qbc` and call `JS_ReadObject` to load.
3. `JS_EvalFunction` to run.

Cost on a typical 500KB app bundle:

| Path | Time |
|---|---|
| Parse JS source | ~50–150ms |
| Load + eval bytecode | ~3–10ms |

A clean **5–15× win** on cold start, the largest single startup
optimization available.

Caveats:

- Bytecode is QuickJS-version-specific. Pin a version; rebuild on
  bump.
- Bytecode includes the atom table for the bundle. Plan the build to
  emit a stable atom IDs (deterministic builds).
- Source maps still apply — bytecode preserves line numbers.

This is one of the **seven highest-leverage actions**.

## Comparing engines

| Engine | Startup | Hot-path JS | Memory | Binary size | Bytecode AOT | Embeddability |
|---|---|---|---|---|---|---|
| **QuickJS / rQuickJS** | very fast | slow (~5–10× off V8) | tiny | ~250KB | yes | great |
| **Hermes** (Meta) | fast | medium (interpreter w/ ICs) | small | ~1.2MB | yes (HBC) | great (used in RN) |
| **primjs** (ByteDance) | fast | medium | tiny | similar to QuickJS | yes | newer; less mature |
| **Boa** (Rust) | medium | very slow | small | small | no | great (pure Rust) |
| **JavaScriptCore** | medium | fast (JIT) | medium | ~30MB | no (uses bytecode internally) | OK on Apple, hard elsewhere |
| **V8 isolate** | slow | fastest | large | ~50MB | snapshot | painful (Node, Deno embed it) |
| **SpiderMonkey** | slow | fast | medium | ~30MB | no public bytecode | painful |

**For Carbon today:** rQuickJS is the right pick. Tiny binary, fast
startup, good Rust ergonomics, deterministic GC.

**For Carbon tomorrow:** Hermes is the alternative if hot-path JS
becomes a bottleneck. Specifically:

- If Solid/Char's reactive update phase is dominated by JS time, not
  by reactive scheduling overhead, Hermes' inline caches buy 2–4×.
- If the codebase is class-heavy and property access shows up in
  profiles, Hermes wins more.
- If the binary size budget allows ~1MB more, the swap is mechanical.

**What to skip:**

- **Boa.** A heroic project but ~10–20× slower than QuickJS in
  benchmarks. Not for production.
- **V8.** The performance is great; the embedding cost (50MB binary,
  complex GC integration, JIT memory permissions) is wrong for Carbon.
- **JavaScriptCore.** macOS-only practically; the Linux/Windows
  ports are not maintained for embedding.

**primjs** (ByteDance's QuickJS fork with ICs and slight JIT) is
worth tracking as a drop-in upgrade in 12–18 months.

## Avoiding allocations on the JS hot path

The most important JS performance technique is **don't allocate**.

Patterns to enforce:

1. **Reuse buffers.** Pass a pre-allocated array to a function that
   fills it; don't return a new array.
2. **Use TypedArrays for numeric work.** A `Float32Array(1024)` is
   one allocation; a `[number, number, ...]` is potentially many.
3. **Avoid template-literal interpolation in hot loops.** Each
   produces a new string.
4. **Avoid closures over loop variables.** Each iteration allocates.
5. **Avoid creating tiny objects** for return values; use multiple
   returns via `[a, b, c]` (a Tuple) reused, or write into out-params.
6. **Don't `JSON.stringify` on the frame path.** It's an allocation
   storm. Bytecode-encode if you must serialize.

For Carbon specifically:

- The **draw block lowering** should produce ops as a flat array of
  TypedArray entries, not an array of objects.
- The **reactive scheduler** should reuse its work-list arrays; never
  allocate a new array per tick.
- **Plugin RPC** marshals via a buffer pool, never per-call
  allocation.

## Realm reuse vs per-call realms

Some embeddings spin a fresh context per JS evaluation for sandboxing.
Don't. Reuse. The cost (3–8ms init) is fatal on hot paths. If you need
isolation, do it via capability tokens, not via realm boundaries.

## Carbon-specific bridge optimizations

These are the levers above and beyond the standard advice.

### Sticky FFI batch

In the DSL, `native fn` already produces typed wrappers. Make every
wrapper:

1. Accept a single args struct (not positional). Avoid argument-vector
   construction.
2. If invoked inside a `batch { ... }` block, queue rather than
   execute. Flush at end.
3. Translate args by writing into a shared TypedArray, then call once.
   Avoid per-arg conversion.

This reduces a 100-call loop to one bridge crossing **even when the
caller didn't write batched code**. Match the React Native bridge
philosophy without RN's overhead.

### Tagged-int signal IDs

Solid's signals identify themselves by closure identity. In Char this
should lower to `u32` IDs, not closures. The reactive graph in Rust
becomes an array indexed by ID; the JS side just passes integers.

### Pre-allocated JS buffers exposed to Rust

At init, allocate a `Uint8Array(64KB)` that lives forever. The Rust
side keeps a pointer to its backing store. Every IPC payload goes
through this buffer. Zero allocation per frame on the bridge.

### Native iterator protocol

JS iteration via `Symbol.iterator` is allocation-heavy (each call
returns `{value, done}`). For native-backed collections (a plugin
returning a list), expose `.length` + `.at(i)` directly; iterate from
JS via `for (let i = 0; i < x.length; i++)`. Older but faster.

## Recommendations, ranked

1. **AOT-compile JS bundle to QuickJS bytecode at build.** ~5–15×
   startup. Effort: S.
2. **Manual `JS_RunGC` during idle frames.** Eliminates GC stutters
   during animation. Effort: trivial.
3. **TypedArray for all bulk numeric data crossing the bridge.**
   Effort: M (touch hot sites).
4. **Pre-allocate one shared scratch buffer for IPC payloads.**
   Effort: S.
5. **Tagged-int signal IDs in Char.** Effort: M, design decision.
6. **Set GC threshold below the default-double; tune to ~5MB-of-new-
   heap-since-last for animation-friendly behaviour.** Effort: trivial.
7. **Audit hot loops for allocation; refactor to reuse.** Ongoing.
8. **Plan a Hermes evaluation in 12 months** in case JS-time becomes
   the bottleneck.

What to defer:

- Swap to V8/JSC. Wrong tradeoffs.
- Custom JIT in QuickJS. Hard, 18-month project, primjs already
  attempting it.
- Boa. Not viable for shipping.
