# Worker Boundary

`worker fn` declares a function that runs on the engine thread. The UI
thread gets back a promise-returning proxy. The two threads share no
mutable state. The DSL plugin enforces the no-shared-state rule by
analysing the function body's free variables at compile time and
rejecting captures that would smuggle UI-thread state into the worker.

## What the worker thread is

In Carbon's runtime model:

- The **UI thread** runs Solid / Char effects, JSX templates, scene-
  graph mutations, IPC dispatch.
- The **engine thread(s)** run plugin commands, asset decoding, layout
  passes, and `worker fn` bodies.

The two communicate via a typed message channel. There is no shared
ArrayBuffer (other than transferable buffers passed explicitly) and no
shared closure environment.

## Recognition

Source:

```tsx
worker fn render(samples: Float32Array): Float32Array {
  return fft(samples);
}
```

After the preprocessor:

```tsx
worker: { fn: function render(samples: Float32Array): Float32Array {
  return fft(samples);
} }
```

The visitor matches the nested label shape and recovers the
`FunctionDeclaration` from `path.body.body[0]`.

## Free-variable analysis

Goal: every identifier referenced in the body must be either

1. A binding declared inside the body (parameter or local), or
2. A binding from the *worker-safe* set.

The worker-safe set is determined at compile time. A binding is
worker-safe if **all** of these hold:

- It's a `const` declaration (not `let` / `var`).
- Its initialiser is one of:
  - a literal (number, string, boolean, null, undefined);
  - an array / object literal whose elements are recursively
    worker-safe;
  - a call to a `Math` / `Number` / `Object` / `Array` / `JSON` static
    method;
  - a call to another `worker fn` declared in the same module;
  - an `import` binding whose module is in the *worker-safe imports*
    table (see below).
- It is not reassigned anywhere (we do a quick scope walk to check).

### Worker-safe imports

A module is worker-safe if it appears in `dsl.config.workerSafeModules`
or matches a hard-coded prefix:

```
"@carbon/dsl-runtime/worker"
"@carbon/types/*"
node:* (path, url, buffer where they're polyfilled in the engine)
*.workers.ts (other split worker modules)
```

User-side modules are worker-safe by default unless they themselves
import from a non-safe module. Detection is recursive but cached by
module path; for the typical app this analysis runs in milliseconds.

### Algorithm

```
analyseWorkerFn(fn):
  let scope = fn.scope
  let captured: { binding, refPath }[] = []
  fn.traverse({
    Identifier(p):
      if p.isReferencedIdentifier():
        let b = p.scope.getBinding(p.node.name)
        if b == null: continue                     // global (Math, console, ...)
        if b.scope contains-or-equals fn.scope: continue  // local
        captured.push({ b, p })
  })
  for c in captured:
    if !isWorkerSafe(c.b): error WRK001 at c.p
```

`isWorkerSafe` reads the binding's `path` and recurses through its
initialiser as described above. We bail with a conservative `false`
rather than walk forever.

### Async / await

A `worker fn` may use `await` inside its body. Awaiting a non-worker
import resolves through the engine-side Promise machinery, not the UI
side, so the captured-binding check still applies normally.

What we **don't** support: a worker fn that returns a function which
captures the worker's state and is then awaited from UI. The DSL
emits `WRK003` if a worker fn's return type is a function type.

## Compile-time JSX rejection

Inside a `worker fn` body, any JSX element triggers `WRK002`. JSX is a
UI-thread construct; a worker creating UI nodes makes no sense.

## Lowering

A module `Spectrum.tsx` containing:

```tsx
worker fn render(samples: Float32Array): Float32Array {
  return fft(samples);
}
```

emits two artefacts:

### 1. UI-side replacement

`Spectrum.tsx` (post-DSL pass):

```ts
import { __workerProxy } from "@carbon/dsl-runtime";
const render = __workerProxy<[Float32Array], Float32Array>("Spectrum#render");
```

### 2. Worker-side side file

`Spectrum.workers.ts` (newly created):

```ts
import { registerWorker } from "@carbon/dsl-runtime";
import { fft } from "./fft";   // because the body referenced `fft`

registerWorker("Spectrum#render", function render(samples: Float32Array) {
  return fft(samples);
});
```

The plugin can't write files itself in a Babel pass, so it pushes a
`WorkerSpec` into `BuildContext.workers`:

```ts
interface WorkerSpec {
  id: string;                       // e.g. "Spectrum#render"
  sourceFile: string;               // original module path
  declaration: t.FunctionDeclaration; // serialised with imports preserved
  requiredImports: ImportDecl[];    // recovered from analysis
}
```

The CLI's bundler reads `dist/.workers.json` and emits the side files.
The `*.workers.ts` files form a separate bundle entry point so the
engine thread loads only worker code, not UI code.

## ID assignment

Worker IDs are `<module-id>#<fn-name>`, where `<module-id>` is the
file's path relative to the project root with extension removed. This
keeps IDs stable across builds and human-readable in tracing.

Two worker fns with the same name in different modules don't collide
(`A.tsx#render` vs `B.tsx#render`). Two with the same name in the
same module would (we forbid this — `WRK004`).

## IPC envelope

The `__workerProxy` and `registerWorker` runtime sit on top of the
engine's worker pool. Wire format (per call):

```
| u32 frame-len | u8 kind | u32 call-id | utf8 worker-id len+bytes | msgpack args |
```

- `kind = 0x01` for call, `0x02` for reply, `0x03` for error.
- args / reply are encoded with msgpack (compact, schema-less,
  supports `Float32Array` natively as `bin` type).
- `call-id` is u32 monotonic; the proxy keeps a `Map<call-id, resolver>`
  to dispatch replies.

See `runtime/src/worker.ts` for the encoder/decoder.

## Failure modes

| Situation | Result |
|---|---|
| Worker returns a value that doesn't msgpack-encode | engine throws; UI proxy rejects with `Error("worker reply unencodable")` |
| Worker throws | engine catches; sends kind=0x03 with `name` + `message` + `stack`; UI proxy rejects |
| Worker pool is saturated | call queues up to `maxQueue` (default 64); past that, proxy rejects with `Error("worker queue full")` |
| Worker panics (Rust-side, native code) | engine restarts the thread; outstanding calls reject with `Error("worker thread restarted")` |

## Diagnostics

| Code | When |
|---|---|
| WRK001 | body references a UI-thread binding |
| WRK002 | body contains JSX |
| WRK003 | return type is a function type (not transferable) |
| WRK004 | two `worker fn`s with the same name in one module |
