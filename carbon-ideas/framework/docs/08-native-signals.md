# Native Signals

Plugins emit events on host channels. `nativeSignal` bridges a channel
into a Char `Signal`.

## Surface

```ts
import { nativeSignal } from "@carbon/char";

const cpu = nativeSignal<number>("sysinfo::cpu_usage", 0);
```

The DSL lowers `native signal cpu = sysinfo::cpu_usage` to that call.
See [`12-dsl-integration.md`](./12-dsl-integration.md) for the DSL-side
mechanics.

## Coalescing

```ts
nativeSignal("plugin::evt", initial, { coalesce: "latest" });
```

| `coalesce` | Behaviour | Use when |
|---|---|---|
| `"latest"` *(default)* | one apply per frame, latest payload wins | most analog signals (cpu %, mouse position, audio level) |
| `"all"` | apply every value as it arrives | the *sequence* matters (log lines, terminal cells, key events) |
| `{ kind: "throttle", everyFrames: N }` | latest, every N frames | debug overlays, low-priority widgets |

`"latest"` routes through the scheduler's coalesced slot keyed
`native:<channel>`. Subsequent values within a single frame replace
the slot's pending fn; only the last one runs at drain.

`"all"` bypasses the slot — each value calls `signal.set` immediately.
The signal's own equality short-circuits identical-value runs.
Effects that depend on the signal still run at most once per frame
unless the value differs each tick.

`"throttle"` is `"latest"` with a frame counter; it skips drains until
N frames have passed.

## Lifecycle

The bridge installs a `host.listen(channel, ...)` and registers
`onCleanup(unsubscribe)` on the active scope. The signal therefore
lives exactly as long as the surrounding component / scope.

A bridge created at app scope (e.g. in `App()`'s body) lives for the
whole app and never unsubscribes. A bridge created in a child
component unsubscribes when that component unmounts.

## Errors

If the channel emits an `Error` value, the bridge calls
`propagateErrorToBoundary(err)` instead of setting it as the signal
value. This makes plugin failures route the same way as render-time
errors:

```tsx
<ErrorBoundary fallback={(e) => <Text>{() => e.message}</Text>}>
  <CpuChart />
</ErrorBoundary>
```

If the `transform` callback throws while interpreting a payload, the
same routing applies.

## Suspending on first value

A native signal that hasn't received its first value can be wrapped
to throw a SuspensePromise:

```ts
function suspendingNativeSignal<T>(channel: string): () => T {
  let value: T | undefined;
  const sig = nativeSignal<T | undefined>(channel, undefined);
  let resolved: ((v: T) => void) | null = null;
  const promise = suspensify(new Promise<T>((res) => (resolved = res)));
  const eff = effect(() => {
    const v = sig();
    if (v !== undefined) {
      value = v;
      resolved?.(v); resolved = null;
    }
  });
  return () => {
    if (value === undefined) {
      const reg = findSuspenseRegistry(currentScope());
      if (reg) reg.register(promise);
      throw promise;
    }
    return value;
  };
}
```

This pattern is opt-in; plain native signals don't suspend.

## Ordering vs in-process signals

In-process `signal.set(...)` notifies observers synchronously and
schedules effects. Native signal arrivals run via the coalesce slot
which is drained at the start of every frame, *before* any lane.
That's deliberate — it means a derive that depends on both a native
signal and a local signal sees a consistent post-burst view of both
inputs.

Within a single frame, the order is:

```
1. coalesce drain      (apply native-signal merges)
2. lane: input
3. lane: normal
...
```

If you write code that depends on this order, write a comment — most
users shouldn't care.

## Retry policies

The bridge does not auto-retry on host failures. The host is
responsible for emitting events; if the host disconnects (plugin
crash) it should emit a designated "channel failed" payload that the
bridge can map to an error.

For higher-level retry policies (e.g. exponential backoff on a
streaming socket plugin), build a derive that wraps the native
signal:

```ts
const value = derive(() => {
  const v = raw();
  if (v.kind === "error") schedule(retry);
  return v.kind === "ok" ? v.value : last;
});
```

We deliberately don't bake this into the framework — different
plugins have different retry semantics and a one-size-fits-all policy
would always be wrong for someone.
