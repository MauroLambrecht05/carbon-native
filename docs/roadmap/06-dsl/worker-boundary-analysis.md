# Worker boundary analysis

The interesting work here isn't the `worker fn` keyword form — that's a presentation choice. The interesting work is the *analysis*: walking the body of a function that will run on the engine thread and rejecting any captured binding that would smuggle UI-thread state into worker code. This is the construct that catches the most insidious class of bug carbon-native can have: "I captured a Solid signal in my FFT routine, the routine ran on the engine thread, the signal accessor reached into the UI thread's reactive graph from the wrong thread, and now I have a heisenbug."

This file describes what the analysis does, why it earns its weight, what shape it takes in each DSL choice, and what survives even if the keyword form is dropped.

## What the analysis does

Given a function intended to run on the engine thread, the visitor walks the body's identifier references and resolves each against Babel's scope chain. Every binding referenced from the body is either:

- declared inside the body (parameter or local — fine);
- a global the engine knows about (`Math`, `Number`, `Object`, `Array`, `JSON`, `console`, etc. — fine);
- a binding from a worker-safe import or worker-safe const declaration — fine;
- something else — rejected with `WRK001`.

A binding is "worker-safe" if all of the following hold:

- it's a `const` declaration (not `let` / `var` — anything reassignable can shift between calls);
- its initialiser is one of: a literal; an array/object literal of recursively worker-safe values; a call to a `Math` / `Number` / `Object` / `Array` / `JSON` static; a call to another worker-safe function in the same module; or an import binding from a worker-safe module;
- it is not reassigned anywhere (a quick scope walk confirms).

Worker-safe modules are determined by:

- a hard-coded prefix list (`@carbon/dsl-runtime/worker`, `@carbon/types/*`, `node:path` and `node:url` and `node:buffer` because the engine polyfills them, `*.workers.ts` for cross-worker imports);
- a config-time list (`dsl.config.workerSafeModules`);
- a recursive analysis: a user-side module is worker-safe by default unless it itself imports from a non-safe module. The result is cached per module path.

The full algorithm, from `carbon-ideas/DSL/docs/07-worker-boundary.md`:

```
analyseWorkerFn(fn):
  let scope = fn.scope
  let captured: { binding, refPath }[] = []
  fn.traverse({
    Identifier(p):
      if p.isReferencedIdentifier():
        let b = p.scope.getBinding(p.node.name)
        if b == null: continue                      // global
        if b.scope contains-or-equals fn.scope: continue  // local
        captured.push({ b, p })
  })
  for c in captured:
    if !isWorkerSafe(c.b): error WRK001 at c.p
```

`isWorkerSafe` reads the binding's path and recurses through its initialiser. Bails with conservative `false` rather than walk forever (cycles in module graphs, deeply nested initialisers, etc.).

## Why this earns its weight

Three reasons.

**The bug it catches is the worst-shape bug in a multi-threaded app.** Capturing a signal accessor in a function that runs on a different thread doesn't crash. It doesn't throw. It doesn't even produce wrong output most of the time. It produces correct-looking output that's subtly stale or subtly wrong, sometimes, depending on race conditions invisible to the developer. Catching this at runtime requires the developer to instrument the worker pool, which they won't, until the bug ships and a customer complains. Catching it at build time prevents the class.

**The analysis is novel.** Most languages with a UI/worker thread split (Flutter's compute, Web Workers, .NET's `Task.Run`) either don't have shared-state semantics to violate (Web Workers — fully separate heap), or have them but no compile-time check (Flutter, .NET — runtime-only enforcement, often via "are you on the main thread?" assertions). Catching this at compile time, by walking captures, is the kind of analysis that pays for itself the first time it catches a real bug and never gets noticed thereafter.

**It composes with the rest of the DSL's analyses.** The same `BuildContext` that holds permissions and assets holds worker specs. The same `did you mean` suggester runs against the worker-safe modules list. The same diagnostic infrastructure that flags `@needs("foo:bar")` flags `WRK001 captured UI binding`. Once the visitor framework is paid for, adding the worker analysis is incremental.

The first reason is the load-bearing one. The carbon-native runtime has a UI-thread / engine-thread split because the engine is where layout, paint, and worker tasks happen and the UI is where Solid effects and JSX render. The split is non-negotiable — it's how we keep the UI thread responsive at 60-144 Hz under load. Anything that lets a developer accidentally bridge the two threads is a footgun. The build-time check is the cheapest way to keep the footgun unloaded.

## Implementation shape

The visitor in `carbon-ideas/DSL/babel-plugin/src/visitors/worker-fn.ts` plus the supporting `scope-analysis.ts` is around 600 lines. The non-trivial pieces:

**Free-variable scan.** Babel's scope tracking gives us most of this. The visitor traverses the function body, identifies every `Identifier` node whose `isReferencedIdentifier()` returns true, resolves the binding via `path.scope.getBinding(name)`, and decides whether the binding is in-scope-or-local (fine) or captured (needs a worker-safety check).

**Worker-safety predicate.** For each captured binding, we recurse through its initialiser. Literals are leaves. Array/object literals recurse element-wise. Function calls require the callee to be a known-safe function (in `Math` / `Number` / etc., or another worker-safe function declared in the module). Imports require the module to be worker-safe (recursive analysis with module-path-keyed cache).

**Conservative bail.** The recursion has a depth limit and a cycle detector. If we can't decide, we say "not worker-safe" and force the user to refactor. False positives are acceptable; false negatives (saying a binding is safe when it isn't) are not.

**Module split.** When the visitor accepts a worker function, it pushes a `WorkerSpec` into `BuildContext.workers`:

```ts
interface WorkerSpec {
  id: string;                           // e.g. "Spectrum#render"
  sourceFile: string;
  declaration: t.FunctionDeclaration;   // serialised with imports preserved
  requiredImports: ImportDecl[];
}
```

The plugin can't write files itself in a Babel pass, so it can only collect specs. The CLI's bundler reads `dist/.workers.json` after Babel finishes and emits the side files (`Spectrum.workers.ts`). Each side file becomes a separate bundle entry point so the engine thread loads only worker code, not UI code.

**ID assignment.** Worker IDs are `<module-id>#<fn-name>`, where `<module-id>` is the file's path relative to the project root with extension removed. Stable across builds (same file, same name → same ID), human-readable in tracing, collision-free across modules.

## Lowering — UI side and engine side

A module `Spectrum.tsx` containing:

```tsx
worker fn render(samples: Float32Array): Float32Array {
  return fft(samples);
}
```

emits two artifacts.

UI-side replacement in `Spectrum.tsx` post-pass:

```ts
import { __workerProxy } from "@carbon/dsl-runtime";
const render = __workerProxy<[Float32Array], Float32Array>("Spectrum#render");
```

Engine-side side file `Spectrum.workers.ts` (newly created):

```ts
import { registerWorker } from "@carbon/dsl-runtime";
import { fft } from "./fft";  // because the body referenced `fft`

registerWorker("Spectrum#render", function render(samples: Float32Array) {
  return fft(samples);
});
```

The proxy on the UI side is a thin function that posts a message to the engine thread, awaits the reply, and returns the result. The registration on the engine side adds the function to a worker dispatch table keyed by ID.

The wire format, per call:

```
| u32 frame-len | u8 kind | u32 call-id | utf8 worker-id len+bytes | msgpack args |
```

`kind = 0x01` for call, `0x02` for reply, `0x03` for error. Args/reply are msgpack-encoded (compact, schema-less, supports `Float32Array` natively as `bin`). `call-id` is u32 monotonic; the proxy keeps a `Map<call-id, resolver>` to dispatch replies.

## What survives in each DSL choice

In Option A (keep all eight), the analysis ships exactly as specified, triggered by the `worker fn` keyword form.

In Option B (subset to five), the analysis ships, but the trigger shape changes. The keyword form goes away; the analysis runs on:

- `workerFn(function name() { ... })` — the most explicit form. The visitor matches a call to `workerFn` whose only argument is a function expression, runs the analysis on the function body, and emits the same UI proxy + engine registration pair.
- `/** @worker */` JSDoc comment on a function declaration or arrow function. The visitor matches the JSDoc tag, runs the analysis, and emits the same lowering. JSDoc is the more boring shape; some teams prefer it.

Both forms produce identical output. The `workerFn(...)` shape has the advantage that it can carry type parameters cleanly (`workerFn<[Float32Array], Float32Array>(fn)`); the JSDoc form requires the function's own type signature to carry them. The reference implementation under Option B would support both.

In Option C (kill entirely), the analysis goes away. Worker functions are plain functions registered explicitly:

```ts
registerWorker("Spectrum#render", function render(samples: Float32Array) {
  return fft(samples);
});
const render = workerProxy<[Float32Array], Float32Array>("Spectrum#render");
```

The developer wires both halves manually, and any captured-state bug is caught only at runtime (or via lint, if we ship one).

The "analysis is the value" property is what makes Option B viable. Dropping the keyword form costs the developer two extra characters per declaration; dropping the analysis costs them the safety guarantee. The decision in `keep-subset-or-kill.md` doesn't have to throw the baby out with the bathwater.

## Compile-time JSX rejection

Inside a worker body, any JSX element triggers `WRK002`. JSX is a UI-thread construct; a worker creating UI nodes makes no sense. This is straightforward to detect — the visitor walks the body and rejects any `JSXElement` or `JSXFragment` node.

This rejection is the same shape as the one inside `draw` blocks (DRW001). The two analyses share infrastructure.

## Async / await in worker bodies

A worker fn may use `await` inside its body. Awaiting a non-worker import resolves through the engine-side Promise machinery, not the UI side, so the captured-binding check still applies normally — the engine's Promise resolver is on the engine thread, not the UI's.

What we don't support: a worker fn that returns a function which captures the worker's state and is then awaited from UI. That would require copying captured state across the thread boundary on each call, which the wire format can't do safely. The DSL emits `WRK003` if a worker fn's return type is a function type. This is a conservative rejection — there are corner cases where it would actually be safe — but the cost of the false positive is low (the developer refactors to a non-function return) and the cost of getting it wrong is high.

## Failure modes at runtime

Even with the build-time check, the runtime has its own failure modes. The msgpack codec can't encode every value (functions, classes with custom behaviour, `undefined`-keyed records); the worker pool can saturate; the worker thread can panic (Rust-side, native code).

Each of these has a specific runtime behaviour:

| Situation | Result |
|---|---|
| Worker returns an unencodable value | engine throws; UI proxy rejects with `Error("worker reply unencodable")` |
| Worker throws | engine catches; sends kind=0x03 with `{ name, message, stack }`; UI proxy rejects |
| Worker pool saturated | call queues up to `maxQueue` (default 64); past that, proxy rejects with `Error("worker queue full")` |
| Worker thread panics (native) | engine restarts the thread; outstanding calls reject with `Error("worker thread restarted")` |

The build-time analysis prevents the captured-binding class. The runtime fallbacks handle the residual classes.

## Two-worker-with-same-name collision

`A.tsx#render` and `B.tsx#render` are different IDs (different module paths). Two worker fns with the same name in the *same* module would collide; the visitor emits `WRK004` when it sees a duplicate.

This matters for refactors: copy-pasting a `worker fn render` from one place in a file to another and forgetting to rename it would produce collisions silently in a less-careful design. The visitor catches it at build time.

## Diagnostic codes

| Code | When |
|---|---|
| WRK001 | body references a UI-thread binding |
| WRK002 | body contains JSX |
| WRK003 | return type is a function type (not transferable) |
| WRK004 | two `worker fn`s with the same name in one module |

`WRK001` is the load-bearing one. Its message points at the captured identifier with a code-frame, names the binding's declaration site, and explains why it's not worker-safe ("this `let` binding is reassignable, which makes it unsafe to share with the engine thread; either declare it `const` or pass the value via the worker function's parameters").

The `did you mean` style applies less here than for typos — the suggestions are "refactor to const, or pass as a parameter, or move into a worker-safe module."

## Comparables

**Web Workers + `postMessage`.** Hard separation: workers and main thread share no memory by default. Captured state isn't a problem because there's nothing to capture. Cost is verbosity: every call is `worker.postMessage({ type: 'fft', samples })`. Carbon's worker fn gets the safety property without the verbosity by checking captures at compile time.

**Flutter's `compute()`.** Single-shot worker dispatch with a single function and a single argument. Runtime check: "are we on the main thread?" Asserts at runtime if violated. No compile-time analysis. Closer to Option C's runtime-only model.

**.NET `Task.Run`.** Captures are syntactically allowed. Runtime semantics depend on the captured object's thread-safety. Catches bugs at runtime; sometimes never catches them (silently inconsistent state).

**Erlang/Elixir actors.** Process isolation: each actor has its own heap, messages are deep-copied on send. No shared state to corrupt. Carbon-native is closer to Erlang in spirit (the engine thread is an actor receiving typed messages) but with JS's shared-heap default, which is what makes the analysis necessary.

**Rust's `Send` and `Sync` traits.** The compile-time check that says "you can't capture a non-`Send` value in a thread spawn." The same shape as the carbon worker analysis, except enforced by the type system rather than a Babel visitor. If we had Rust's type system in JS, we wouldn't need the visitor — but we don't, and the visitor recovers most of the property.

The Rust comparable is the most informative. The worker analysis is doing what `Send` does in Rust, except for a JavaScript subset. It's a niche but high-leverage analysis.

## Performance

The analysis runs once per worker function declaration. The free-variable scan walks the body's identifiers (linear in body size). The worker-safety check recurses through initialisers, with caching by binding identity and module path. For a typical app with a dozen worker functions, the analysis costs around 5 ms total — well below the noise floor of a Babel build.

The cached module-safety map is the trick. A module's safety status doesn't change between worker functions, so we compute it once per module per build. A monorepo with hundreds of modules pays the cache-build cost once.

## Connecting to the runtime

The lowered code imports `__workerProxy` and `registerWorker` from `@carbon/dsl-runtime`. Those helpers wrap the engine's worker pool. The pool itself is implementation territory in `framework/` and is not the DSL's concern. The DSL guarantees that the IDs are stable, the IPC wire format is what the spec says, and the captured-binding rule is enforced at build.

The connection: the DSL hands the runtime a list of `(id, function)` pairs and a list of UI-side proxies that talk to those IDs. The runtime decides how to schedule, pool, and dispatch. Crisp boundary.

## Why this analysis isn't part of TypeScript itself

A reasonable question: TypeScript has structural types and a type system; couldn't this analysis live in `tsserver` instead of in a Babel visitor?

The answer is no, for one specific reason: TypeScript doesn't have the concept of "this binding is shared with another thread." `Send`-style information is not in the type system. We could approximate it with branded types ("a value of type `WorkerSafe<T>` is OK to capture in a worker fn"), but the developer would have to wrap every binding manually, which defeats the ergonomic win.

The Babel-visitor analysis is the cheap version of "have the types know about thread-safety." It's not as principled as a real `Send` system, but it's tractable. A v3+ direction is to formalise the rules in a TypeScript plugin (tsserver extension) so the IDE shows the warnings inline; today the warnings show in the build output, which is acceptable for v1.

## Open sub-questions

1. **Should the worker-safe-module list be configurable, or hard-coded?** The reference implementation supports both: a hard-coded prefix list plus a config-time `workerSafeModules`. Default: keep both; the config is rarely needed but useful for design-system packages.
2. **Should the analysis report multiple captured bindings per call?** Today it reports the first. Multiple-error recovery is awkward in Babel. Default: first-error per worker fn; users iterate.
3. **What about imports from the user's own modules that happen to be worker-safe?** The recursive analysis handles this. Cycles in the module graph are bailed conservatively. False positives (saying "not safe" when it is safe) are acceptable; false negatives are not.
4. **Should the rejection of `let` captures be relaxed for `const`-after-init patterns?** Some users write `let x; x = computeOnce();` and expect `x` to be effectively `const`. The analysis is conservative: a `let` binding that's assigned anywhere is treated as reassignable. Default: keep the conservative rule; users refactor to `const` or pass as parameter.
5. **What about `globalThis`?** A worker body that reads `globalThis.foo` is reading the engine's global, not the UI's. The analysis treats `globalThis` access as worker-safe (same as `Math` / `console`). This is correct because the engine's globalThis is the engine's, not the UI's.

These can wait. The analysis as specified is what ships in any DSL choice that keeps the worker check.
