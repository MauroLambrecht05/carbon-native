# Lifecycle

Char's lifecycle has more granularity than Solid's. It's all built on
one primitive — the `Scope` — used at five different scales.

## Scopes

| Scope | Created | Disposed | Use for |
|---|---|---|---|
| `app` | `mount()` | `unmount()` | engine connection, app singletons |
| `component` | inside `jsx()` for a function component, or `<Show>` / `<For>` per branch / item | when its parent removes it from the tree | most things |
| `frame` | `frameScope(fn)` | end of current frame | scratch values that don't survive a frame |
| `pass` | `passScope(fn)` | end of the draw / layout pass | per-pass GPU resources |
| `gesture` | `gestureScope(fn)` | gesture ends or cancels | drag offsets, pointer captures |

The scope class is the same — `core/src/lifecycle/scope.ts`. The kind
is a string, used for devtools and disposal triggers but not for
behaviour. Cleanups always run LIFO.

## Component scope and what's in it

When a function component runs, the JSX runtime opens a `component`
scope around the call. Anything created during the call attaches:

- `signal`, `derive`, `effect` — register their dispose hook on the
  scope so they tear down with the component.
- `onMount`, `onCleanup`, `onFrame`, `onLayout`,
  `onVisibilityChange` — append to scope-local hook arrays.
- Native subscriptions via `nativeSignal` — register an unsubscribe.

When the parent removes the component (e.g. `<Show when>` flips), the
parent disposes the component's scope. LIFO disposal ensures children
tear down before parents.

## Hook contracts

### onMount

Fires once, after the first paint of the mount tree. We hook the host's
`post-paint` frame signal once and walk the scope tree firing all
mount hooks. Re-using the same component scope (e.g. via
`<ErrorBoundary reset>`) does not re-fire mount.

### onCleanup

Fires when the surrounding scope disposes. Inside an effect, the
"cleanup" returned from the body is *not* this — that one runs before
each re-execution of the effect. Use `onCleanup` for the
component-scoped teardown.

### onFrame

Runs on every frame while the component is *visible*. The framework
pauses callbacks for hidden subtrees automatically:

- The renderer attaches a `host.onVisibility(handle, ...)` to the
  component's primary node.
- Visibility flips set a flag the `onFrame` callback consults.
- A re-show resets the per-callback frame timer; the first frame after
  re-show fires with `dt = 16ms`.

### onLayout

Runs after each layout pass that affected the component's primary
node, with the measured `Box`. Scheduled in the `post-layout` lane.

### onVisibilityChange

Fires when the host reports the primary node became visible / hidden.
Both signals fire — including the initial visible-on-mount, depending
on host policy.

## frameScope

```ts
frameScope(() => {
  const buf = engineAllocBuffer(1024);
  onCleanup(() => engineFreeBuffer(buf));
  drawIntoBuffer(buf);
});
```

The cleanup runs at end of the *current* frame, regardless of whether
the surrounding component scope is still alive. Useful for transient
GPU buffers, per-frame layout caches, etc.

The scope nests inside whatever was active when it opened — typically
a component scope. The component's cleanup will dispose any
frame-scoped child that hasn't disposed itself, so leaks are bounded.

## passScope

Synchronous. The scope opens, the body runs, the scope disposes
immediately on body exit. Designed for the very narrow case of a draw
pass that allocates scratch and frees it on the same call stack.

## gestureScope

```ts
function Draggable() {
  const offset = signal({ x: 0, y: 0 });
  return (
    <View
      onPointerDown={(e) =>
        gestureScope(() => {
          const start = { x: e.x - offset().x, y: e.y - offset().y };
          onCleanup(() => console.log("gesture ended"));
          // …
        })
      }
    />
  );
}
```

The body returns immediately; the scope itself stays alive until the
gesture ends or cancels. The gesture system disposes the scope when
the host emits the matching pointer-up / pointer-cancel.

A gesture scope's cleanups run no matter how the gesture ends — a
graceful release, a cancel, or the component unmounting mid-gesture.

## Suspense scope

`<Suspense>` opens a normal `component` scope but tags it with a
`__suspense` registry. Components inside that *throw* a
`SuspensePromise` (a tagged `Promise<void>`) during render get caught
at the boundary; the promise is registered, the fallback renders, and
the boundary re-attempts the children once the registry's pending
counter returns to zero.

```tsx
<Suspense fallback={<Spinner />}>
  <ProfileBody id={id()} />
</Suspense>
```

`ProfileBody` may throw when reading a `nativeSignal` that has not
received its first value (the bridge wraps the read in a suspense
throw if registered). The boundary holds; once the value arrives, we
re-render once.

## ErrorBoundary scope

Mirrors Suspense. The boundary tags its scope with `__errorBoundary`,
a function that takes the error and sets the boundary's `error`
signal. The error channel walks the active scope chain on
`propagateErrorToBoundary(err)` looking for that marker.

Reset re-creates the inner scope and re-renders children. Errors
during the re-render bubble back to the boundary.

## Async cancellation

An effect whose body is `async` registers itself as the holder of the
in-flight promise. If the effect's dependencies change before the
promise resolves, the next run fires; the previous run's resolution is
discarded by closing over a generation counter:

```ts
effect(() => {
  const id = currentId(); // tracked
  const myGen = ++gen;
  asyncFetch(id).then((data) => {
    if (myGen !== gen) return; // stale — bail
    apply(data);
  });
});
```

This pattern is documented; the framework does not auto-wrap async
effects (we'd have to take a position on Promise identity which has
been controversial) but the pattern is short enough to write inline.

For DSL-emitted `using fh = await plugin.openFile(...)`, the
disposable's cleanup runs both on graceful exit and when the effect
re-runs — that's the half of cancellation the language gives us for
free.
