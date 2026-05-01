# Stores

Char ships an opt-in store primitive in `@carbon/char/store`. It exists
because flat signals are a poor fit for hierarchical state.

## Surface

```ts
import { createStore } from "@carbon/char/store";

const [state, setState] = createStore({
  user: { name: "ada", age: 36 },
  prefs: { theme: "dark" },
});

state.user.name;        // "ada", subscribes the consumer to that leaf
setState("user", "name", "grace");
setState("prefs", "theme", (prev) => prev === "dark" ? "light" : "dark");
setState({ user: { name: "ada", age: 36 }, prefs: { theme: "dark" } });
```

The proxy returns leaf values as the actual primitives (not wrapped
accessors). Reads are tracked at leaf granularity; an effect that
reads `state.user.name` re-runs when the name changes but not when
`state.prefs.theme` does.

## Why a store at all

A signal-of-an-object forces every consumer of any leaf to re-run on
every write. Splitting into many signals is verbose and breaks down
when state is dynamic / nested.

A proxy-based store gives:

- leaf-granular tracking,
- ergonomic path setters (`setState(...path, value)`),
- structural sharing for snapshots (we shallow-clone per branch on
  write so user-held refs don't see in-flight mutations).

## Why opt-in

- Proxy traps cost. We don't want every prop in JSX paying that cost
  when it could just be a primitive.
- Many apps need only a few signals plus derives.
- Store implementations have multiple legitimate designs (immer-style
  immutable, proxy-mutable, lensed). Shipping one in the core would
  freeze us into it.

`@carbon/char/store` is the framework's recommended one. Apps with
different opinions can swap it for a community package; nothing in the
framework hard-depends on stores.

## Implementation

`core/src/store/store.ts`. Each accessed *leaf* path gets a lazy
`signal`. The proxy:

- on read at primitive leaf: `getLeaf(path, value)()` — tracked.
- on read at object: returns a new proxy bound to the deeper path.
- on write: throws (writes go through the setter only).

The setter:

- with one object arg: replace whole snapshot, refresh every known leaf
  signal.
- with `(...path, value)`: update one leaf.

Snapshots use a recursive shallow clone so immutable consumers can
hold references safely. We don't deep-clone primitives or terminal
arrays — the contract is "values you put in stay logically immutable".

## Diffing semantics

Store writes update **only the targeted leaf's signal**. A wholesale
replacement walks the existing leaf map and re-sets each one;
intermediate object identities change in the snapshot but the leaf
signals reflect only the actual primitive deltas.

This means a top-level swap of an entire branch only triggers leaves
that *differ*. Identical branches stay quiet.

## Comparison with Solid's createStore

Solid's `createStore` uses a similar proxy pattern. The differences:

- Char's proxy refuses direct property writes — there is no
  `state.user.name = "x"`. We require the setter for the same reason
  a banker requires a deposit slip: write paths route through one
  audit point, which devtools can hook.
- The setter accepts variadic paths but no lens/spread sugar
  (`setStore(state, "user", produce(u => u.name = "x"))` is *not*
  supported). We chose the simpler positional form.
- No `reconcile` helper — wholesale replacement just compares per leaf.

If you need richer ergonomics (immer, lenses), wrap the setter.

## When to reach for it

- Your state has more than two levels of nesting.
- Multiple components read different leaves of the same data structure.
- You'd otherwise be writing many parallel signals.

## When not to

- A small handful of orthogonal pieces of state. Just use signals.
- Frequently-replaced top-level shapes. The diff cost of "every leaf
  re-set" can outweigh the granularity benefit; signals of immutable
  records may be cheaper.
- Hot paths where every read goes through a Proxy trap. Convert to a
  derive of the immutable snapshot for the hot consumers.
