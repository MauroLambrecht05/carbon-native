# Reactivity

Char's reactivity is fine-grained, auto-tracked, and frame-aligned.
Three primitives, three utilities — that's the whole public surface.

```ts
import { signal, derive, effect, batch, untrack, flushSync } from "@carbon/char";

const count = signal(0);
const doubled = derive(() => count() * 2);
effect(() => console.log("doubled is", doubled()));

count.set(5);   // logs "doubled is 10" on the next scheduler drain
```

## signal

```ts
signal<T>(initial: T, opts?: { equals?: ((a: T, b: T) => boolean) | false; name?: string }): Signal<T>
```

A settable cell. Read with `count()`, write with `count.set(next)`,
update with `count.update((prev) => next)`.

- `equals` short-circuits propagation when the new value equals the
  current value. Default is `Object.is`. Pass `false` to disable
  short-circuiting (always-notify).
- `subscribe(fn)` is an external-callback API for code that lives outside
  the reactive graph (e.g. integrations with imperative APIs). It opens an
  effect under the hood; the disposer cleans up.

Writes are **eager** for the value, **deferred** for effects. After
`count.set(5)`, `count()` returns 5 immediately; downstream effects do
not run until the next scheduler tick. See
[`04-scheduler.md`](./04-scheduler.md).

## derive

```ts
derive<T>(fn: () => T, opts?: { equals?: ...; name?: string }): Derived<T>
```

A memoised, lazy computation. Tracked reads inside `fn` become
dependencies; a dependency change marks the derive *possibly stale*; the
next read validates and recomputes if any source actually changed.

A derive is also **glitch-free**: a downstream consumer of two derives
that share an upstream signal sees a consistent view — both derives
update before the consumer reads either. The mechanic is push-pull
marking; see [`03-reactivity-internals.md`](./03-reactivity-internals.md).

Derives compute eagerly *once* at construction so that `derive(fn)()`
returns a real value on the first read without forcing a validate path.
Subsequent recomputes are lazy.

## effect

```ts
effect(fn: () => void | (() => void), opts?: { lane?: Lane; defer?: boolean; name?: string }): Effect
```

Runs the body, tracks reads, re-runs on dependency change. The body may
return a cleanup function — it runs before each re-execution and on
disposal.

Options:
- `lane`: scheduler priority — `"input" | "normal" | "layout" | "post-layout" | "idle"`.
  Default `"normal"`. See the scheduler doc for what each lane is for.
- `defer`: delay first run to the next scheduler drain instead of running
  synchronously.

## batch

```ts
batch(fn: () => T): T
```

Multiple writes inside `batch` still notify each observer once per write,
but observer state-mark-and-schedule is identical regardless of whether
writes are batched — it's a useful semantic only in combination with
custom equality (you might write a value back to its original within the
batch and avoid spurious effect runs).

The bigger reason `batch` exists is symmetry with Solid and clarity at
the call site: it's a structured "all these writes belong together"
marker that the dev tools can group.

## untrack

```ts
untrack(fn: () => T): T
```

Read without subscribing the surrounding tracker. The classic case: you
need the *current* value of a signal inside an effect but you don't want
that effect to re-run when the signal changes.

```ts
effect(() => {
  const k = key(); // tracked
  const value = untrack(() => store.get(k)); // not tracked
  console.log(value);
});
```

## flushSync

```ts
flushSync(): void
```

Drain the scheduler queue right now. Tests use this constantly; production
code should rarely need it (the one legit use is when you absolutely must
run effects before returning control to a third party that is about to
read state).

Be aware: flushSync runs every queued effect across all lanes
synchronously, in the same phase order as a frame tick. It does **not**
ask the host to lay out or paint.

## Side-by-side with Solid

| Solid | Char |
|---|---|
| `createSignal` | `signal` (returns one accessor with `.set` / `.update`, not a tuple) |
| `createMemo` | `derive` |
| `createEffect` | `effect` |
| `createRoot` | `mount` opens the root scope automatically |
| `untrack` | `untrack` |
| `batch` | `batch` |
| `on` (helper) | not provided — write the dependency explicitly |

We use a single accessor instead of Solid's `[get, set]` tuple because
component code reads more often than it writes; conflating the read and
write into one identifier with attached methods reduces surface area.

## What we don't ship

- `createResource` — Char has `nativeSignal` (which already coalesces and
  cancels) plus async effects with stale-await cancellation. See
  [`08-native-signals.md`](./08-native-signals.md).
- `createMutable` — too easy to leak intent. The opt-in `createStore`
  primitive (see [`09-stores.md`](./09-stores.md)) gives the same
  ergonomics with a clearer setter contract.
- An animation library — the engine handles motion via interpolated
  styles and the scheduler's frame phases.
