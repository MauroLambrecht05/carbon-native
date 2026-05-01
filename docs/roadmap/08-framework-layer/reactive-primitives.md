# Reactive primitives

The basic vocabulary every Carbon application uses. Signals, effects, memos — and a small set of carbon-specific extensions on top. This file describes what's there, what we add to Solid's stock vocabulary, and the rationale behind each addition.

## What we inherit from Solid (and don't re-implement)

Solid already has a mature, fast, fine-grained reactive system. We do not re-implement it. Instead, we layer extensions and use Solid's existing primitives as-is:

- **`createSignal<T>(value)`** — a reactive container holding a value of type `T`. Reads track a dependency on the signal; writes notify dependants. The single most-used primitive in any Solid app.
- **`createEffect(fn)`** — runs `fn` initially and re-runs it whenever any signal it reads changes. The bridge between reactive state and side effects (DOM mutations in web Solid; node-attribute mutations in carbon).
- **`createMemo<T>(fn)`** — like `createEffect`, but caches a computed value of type `T` and only re-runs when dependencies change. Saves work compared to recomputing in multiple effects.
- **`createResource(source, fetcher)`** — async-aware reactive value with `loading` and `error` states. The wrapper for "go fetch this thing, become reactive when it arrives."
- **`onMount` / `onCleanup`** — lifecycle hooks. `onMount` runs once after the owning component is added to the tree; `onCleanup` runs when the component is removed.
- **`untrack(fn)`** — read signals inside `fn` without creating a tracked dependency. Used when an effect needs to read a signal but shouldn't re-run when it changes.
- **`batch(fn)`** — run multiple writes inside `fn` and only fire downstream effects once at the end. The standard "I'm updating five fields atomically; please don't trigger five re-renders" primitive.
- **`<Show>`, `<For>`, `<Index>`, `<Switch>`, `<Match>`, `<Suspense>`, `<ErrorBoundary>`** — control-flow components. We use Solid's directly; they're tested, they work, they're idiomatic for Solid devs.

This is most of what an app actually needs. A new app can be written using only this vocabulary plus JSX, and it works.

## What we add — and why

The carbon-specific additions are small in number and each one solves a problem the stock Solid surface doesn't:

### `createPersistentSignal<T>(key, defaultValue)`

A signal whose value persists across app launches. Backed by the OS-conventional state directory (`%APPDATA%`, `~/Library/Application Support/`, `~/.local/share/`). Reads are synchronous from an in-memory cache; writes flush to disk asynchronously with debounce.

Why it's a primitive: every desktop app has settings — window size, theme preference, last-opened file, etc. Without this, every app re-implements the same persistence pattern, usually with a bug somewhere (forgets to debounce, race-conditions on first launch, doesn't handle corrupted JSON). Centralising it gets the bugs out once.

Capability footprint: requires `fs.read` and `fs.write` scoped to the app's own state dir. The capability is implicit (every app gets it; it's not gated through `@needs`) because it's about the app's own data, not user data.

### `nativeSignal<T>(channel, initial, options)`

A signal whose value is fed from a native plugin's event stream. The `channel` parameter is a plugin-namespaced event name (`"carbon-clipboard::changed"`); the `initial` value is what the signal returns before the first event arrives; `options` includes coalesce policy.

The coalesce policies are the carbon-specific innovation. Plugins can produce events at very different rates than the UI can consume. Three policies:

- **`latest` (default)** — the signal always reflects the most recent event. If the plugin produces 60 events per second and the UI runs at 144 Hz, the signal updates at 144 Hz with the most recent event each frame. Older events are dropped. Suitable for sensor-style inputs (clipboard contents, mouse position from a plugin, microphone level, etc.).
- **`all`** — the signal's value is an array of events received this frame, drained at frame start. Suitable for events you want to process as discrete (a chat message arriving, a notification firing). Reading the signal in an effect that processes each event in turn doesn't lose any.
- **`throttle(ms)`** — the signal updates at most once per `ms` milliseconds with the latest value. Suitable for "I want updates but not faster than every 100 ms because the work I do is expensive."

Why it's a primitive: the alternative is every app authors a custom listener-plus-coalesce-plus-cleanup pattern. Each app gets it slightly wrong. Putting the policy in the primitive makes the right choice the obvious one.

### `useBox(ref)` and `useMeasured(ref)`

Hooks (in the React-hook sense; but Solid-shaped — they create signals tied to the owning component's lifetime) that read post-layout state. `useBox` returns the bounding rect (`{x, y, width, height}`); `useMeasured` returns the laid-out size (`{width, height}` only, slightly lighter).

These run in the post-layout lane (per `lane-aware-scheduler.md`), so they're guaranteed to read the current frame's layout values, not stale ones from the previous frame. Updates to the underlying ref's layout fire the signal in the next frame, allowing scroll-linked or measurement-driven UI patterns.

Why it's a primitive: without it, "I need the actual rendered width of this element to position something else" is a perpetual pattern. In React, this is the `ResizeObserver` plus `useLayoutEffect` plus state plus careful dependency-array dance. In carbon-native, it's `const { width } = useMeasured(ref)`. The hook owns the lane discipline.

### `createStore<T>(initial)` (Solid-shaped, with carbon extensions)

Solid has `createStore`. Our wrapper adds:

- **Leaf-granular tracking via opt-in proxy** — a deeply-nested store auto-subscribes effects to only the leaves they actually read, not the whole subtree. Solid's stock store does some of this; ours extends it for carbon's typical workloads (settings trees, document state).
- **Persist integration** — pass `{persist: "key"}` and the store is auto-backed by `createPersistentSignal` semantics, with the JSON shape of the store mirrored to disk.
- **Time-travel debug hook** — in `dev` mode, store mutations are recorded and made available to the inspector (`10-devtools-and-testing/inspector-panels.md`). In release builds, the recording is stripped.

### `flushSync(fn)`

A test-time-and-occasional-runtime helper. Forces all pending effects to run synchronously instead of waiting for the next scheduler tick. Equivalent to React's `flushSync`; primarily for testing scenarios where "trigger update X, immediately read state Y" needs to be deterministic.

In dev, also used by the dev-mode inspector when it needs an up-to-the-microsecond snapshot. In release, callable but rarely needed.

### `createScope(scopeKind)` and family

The carbon-specific scope tree (per `framework/docs/00-architecture-overview.md`'s scope-tree concept) is exposed via `createScope`. The basic scopes are: `frame`, `pass`, `gesture`. App authors rarely create scopes directly; framework primitives like `<Canvas>` and gesture handlers create the right scopes internally.

The scope tree matters for cleanup ordering — when a `<Canvas>` unmounts, every `frame` scope created within it is disposed, which in turn disposes any subscriptions, animations, or resources tied to those frames.

## What we explicitly do NOT add

- **A custom hook system replacing Solid's primitives.** Solid's primitives are good. Inventing parallel APIs (`useCarbonSignal`, `useCarbonEffect`) confuses developers and provides no value.
- **Async signal primitives beyond `createResource`.** `createResource` covers async fetching; everything else is composable from signals + effects + promises. Adding `createAsyncSignal`, `createPromiseSignal`, etc. is API sprawl.
- **A reactive list primitive distinct from `<For>`.** `<For>` works; ergonomic patterns (`mapSignal`, `filterSignal`, `reduceSignal`) are app-author concerns or library-author concerns, not framework primitives.
- **Time-travel as a primitive.** The inspector records; replay is a debug-tool capability, not an application primitive.

## How additions are gated

The bar for adding a new primitive: it has to solve a problem that has been independently invented at least three times in app code, AND the solution has to have a non-trivial common implementation that's worth centralising.

`createPersistentSignal` passes both bars. `nativeSignal` passes both. `useBox` passes both. The hypothetical `createDebouncedSignal` does not (apps can compose it from signal + effect + setTimeout in three lines).

We err on the side of fewer primitives. Too many primitives is the failure mode every framework eventually hits; we choose the opposite.

## TypeScript shape

Every primitive is fully typed. Generics propagate. Inference works. The shape is:

```ts
const [count, setCount] = createSignal<number>(0);
// count: () => number; setCount: (v: number | ((prev: number) => number)) => void

const settings = createPersistentSignal<Settings>("app-settings", { theme: "dark" });
// settings: PersistentSignal<Settings>

const clip = nativeSignal<string>("carbon-clipboard::changed", "", { coalesce: "latest" });
// clip: () => string; updates from native

const ref: Ref<HTMLDivElement> = createRef();
const { width } = useMeasured(ref);
// width: () => number
```

Where Solid's existing primitives use tuple-return-shape `[get, set]`, ours follow that convention. Where they use object-return-shape, ours follow that. We don't depart from Solid's idioms when it's not necessary.

## Plugin authors' interaction with reactive primitives

A plugin author who wants their plugin to expose a reactive value to JS code uses the host-provided helper `host_emit_signal_update("plugin-name::channel", value)`. The kernel routes this to any `nativeSignal` consumers.

Plugins do NOT see the signal's reads or writes from the JS side; they only push values and receive command invocations. This keeps the boundary clean and lets plugins evolve their internal threading without breaking app reactivity.

## Performance characteristics

- Reading a signal: 1–3 ns (a property access plus a lazy dependency record).
- Writing a signal: 1–3 ns plus the cost of any waking effects.
- Effect re-run from a single signal change: 50–150 ns (in QuickJS bytecode), plus the cost of the effect body.
- `nativeSignal` per-frame drain: 1–5 microseconds for typical event volumes.
- `useBox`/`useMeasured` post-layout read: 5–20 nanoseconds (cached layout result is read directly).

These are the expected numbers. Tracy zones (`02-binary-size-and-cold-start/tracy-instrumentation.md`) will measure reality once they're wired up.

## Open sub-questions

1. **`createPersistentSignal` and capability scope.** Should it be granted implicitly (every app gets app-state-dir read/write) or explicit via a new `app.state` capability? Implicit is more ergonomic; explicit is more disciplined. The lockfile question.
2. **`nativeSignal` channel naming.** `"plugin::channel"` is the current convention. Tauri uses `"plugin:event"`. Do we follow Tauri's shape for ecosystem compatibility, or stay with `::` because it reads better?
3. **Time-travel hook in `createStore` — opt-in or default?** Recording every store mutation has nonzero overhead. Probably opt-in via dev-mode flag. Worth being explicit.
4. **Scope tree primitives — exposed publicly or framework-internal?** Apps probably never need to create scopes directly; framework components manage them. But making them framework-internal forecloses third-party scope-aware patterns. Probably "exposed but rarely-used."
5. **What about `createEffect`'s ordering when many effects depend on the same signal?** Solid's stock answer is "registration order"; our scheduler reorders by lane (`lane-aware-scheduler.md`). The interaction is settled by the scheduler but worth documenting.
