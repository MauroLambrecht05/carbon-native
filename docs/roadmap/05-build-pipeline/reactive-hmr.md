# Reactive HMR

The build cache (`build-cache.md`) gets warm rebuilds to ~10 ms; the worker pool and incremental graph (`incremental-graph.md`) get edit-one-file warm rebuilds to ~30–50 ms. Both numbers are pipeline numbers — they describe how fast new bytes reach the kernel. Neither says anything about what happens after the bytes arrive. Today, after the bytes arrive, the kernel re-evaluates the whole bundle: every signal resets to its initial value, every scroll position snaps to top, every expanded panel collapses, every in-flight network request cancels, every form's contents vanish. The visible delay between save and the next paint is around 200 ms, which is fast in absolute terms; the *experience* is a 5-second one because the developer has to manually restore the state they were inspecting before the change reached them.

Reactive HMR is the mechanism that takes that experience from "200 ms reload with state loss" to "80 ms swap with state preserved." It is the load-bearing dev-loop differentiator the source material (`carbon-ideas/features/architecture/09-dsl-and-build-pipeline.md§D-083`) flagged as one of the underrated wins of the framework. It sits at the seam between this epic and `08-framework-layer/`: the build pipeline has to emit something the framework can use to swap a function body in-place; the framework has to expose a swap point at a known boundary so the swap doesn't tear an in-progress render.

This file is the feature brief. It describes what gets swapped, what the structural hash covers, when the framework falls back to a coarser strategy, and the specific contract between the pipeline and the lane-aware scheduler that makes the swap atomic.

## What "state-preserving" actually means

The promise is concrete: after a typical edit (function body change, JSX literal tweak, logic fix in an event handler), the running app keeps its scroll position, its expanded panels, its selected tab, its form contents, its in-flight queries, its derived signals, its scope-graph attachments. The component renders against the new function body but with the same signals it had before. To the developer, the change appears instantly without re-navigating to the screen they were looking at.

The promise is bounded. Some edits do reset state and they have to — adding a new signal to a component means there's no old value to preserve, so it initialises fresh; renaming a prop means old call sites no longer match, so they re-render with new props; changing the component's shape (its signal subscription topology) means the framework can't honestly tell whether the old reactive node still describes the new component, so it tears down. The system tells the truth about which edits preserve state and which don't, and the *common* edit is in the preserve-state class. That's where the user-visible win lives.

The fallback ladder, ordered:

1. **Body swap.** The function body changes; the structural hash matches; the reactive node is reused; signals, effects, refs, and DOM-equivalent (scene-graph) attachments stay attached. ~80 ms end-to-end.
2. **Module swap.** The module's exports changed but no other module imports the changed shape; the framework re-evaluates that module's body, instantiates new component closures, but keeps the rest of the graph alive. ~120 ms.
3. **Subtree remount.** The component's structural hash changed but a parent component's didn't; the parent's render survives, only the changed subtree remounts with fresh state. ~150 ms.
4. **Full reload.** Anything else, or the framework detected a mismatch it can't safely repair (worker spec changed, capability requirement changed, plugin shape changed). The kernel re-evaluates the whole bundle. ~200 ms with state loss.

The pitch is "80% of edits land at level 1, 15% at level 2, 4% at level 3, 1% at level 4." Those percentages are taken from Vite's HMR adoption telemetry on Solid apps and are roughly what we expect from a TSX project of typical shape. The actual percentages will vary by project and the system reports them honestly in the dev banner.

## The structural hash

The DSL pass (whichever option lands in `babel-future.md`) emits, alongside the per-component code, a structural hash that captures what *can't* change while keeping the existing reactive node alive. The hash is per-component, not per-module, because module-level granularity would force a remount on any function-body change anywhere in the file.

What the hash covers:

- **Signal subscription shape.** The set of `createSignal` / `createMemo` / `createEffect` calls in declaration order, with the type of each (signal, memo, effect, resource). Adding a signal changes the hash; removing one changes it; reordering them changes it.
- **Prop shape.** The TypeScript type of each prop the component declares (or `any` if untyped). Renaming a prop changes the hash; adding one changes it; changing a type changes it.
- **Effect topology.** The number of effects and their dependency-shape declarations (`createEffect(() => { ... read(a); read(b); })`'s dependency set is `{a, b}`; if it becomes `{a, b, c}`, the hash changes). The body of each effect is *not* in the hash — only its dependency set is.
- **Resource handles.** The set of `createResource` / `createAsync` / `useQuery`-like calls, keyed by their cache key shape.
- **Scope-graph attachments.** Calls to scope helpers (`useFrameScope`, `usePassScope`, `useGestureScope` from the Char extensions per `08-framework-layer/lane-aware-scheduler.md`) plus the scope keys they attach to.
- **Native bindings.** `nativeSignal(...)`/`onEvent(...)` calls, keyed by their channel name.
- **Worker spec hashes.** Any `workerFn(...)` declarations within the component, by their structural hash (which the worker-pass already computes).

What the hash does **not** cover:

- The *body* of the render function. The whole point — body changes are the common edit and have to land at level 1.
- The body of effects, callbacks, event handlers, derived computations. Same.
- JSX content, attribute values, inline expressions. Same — these are the most edited parts of the file.
- Comments, formatting, whitespace, internal `let` bindings, helper function definitions. These don't change semantics.

The hash is computed during the DSL pass and emitted alongside the lowered code as a comment annotation:

```ts
// @carbon-hmr-shape: 7a3f9c1b2d4e5f60
function ProductCard(props: { id: string }) {
  const [count, setCount] = createSignal(0);
  const total = createMemo(() => count() * 2);
  // ...
}
```

The kernel reads these annotations during reload. For each component declaration in the new bundle, it looks up the same component (by stable identity — see below) in the running graph and compares hashes. Match → swap function body; mismatch → fall to next level.

## Stable component identity

Identifying "the same component" across a reload is harder than it looks. The function name (`ProductCard`) isn't unique because two files can declare `ProductCard`. Module path plus name (`./screens/Products.tsx#ProductCard`) is unique but breaks if the user moves the file. The pipeline emits a stable identity that combines:

- The file's path relative to the project root (forward-slash normalised, lowercased on case-insensitive filesystems).
- The exported name (or a positional identifier for default exports and inline components).
- A small sequence number that increments for nested anonymous components within the same exported component (`ProductCard$inner1`).

This identity is committed to the cache value and to the emitted bundle. The kernel keeps a map of identity → reactive node. On a save, identities that match get the swap; identities that vanished get torn down (their component disappeared); identities that appeared get fresh-mounted. File renames break the identity (the path changes); editor-shaped renames are an `f` shape (the user did a refactor, the state would not have survived their intent anyway).

The identity is **not** a hash of the function body. A function body change must produce the same identity so the swap can find the running node. The identity is purely positional.

## The swap protocol

Once the kernel has the new bundle and has matched components by identity, the swap happens at a specific point in the frame loop. It must not happen in the middle of a render pass — that would tear an in-progress reactive computation and produce undefined behaviour. It also must not happen during user input handling — a click handler swapping out from underneath itself is the worst kind of bug.

The lane-aware scheduler (`08-framework-layer/lane-aware-scheduler.md`) defines a sequence of lanes that run in fixed order each frame: input → default → idle → post-layout. The HMR swap lands in a dedicated **hmr-quiesce** lane that runs before input, after the previous frame's post-layout has settled, and before any new work for this frame begins. The kernel runs:

1. Receive bundle-ready signal from the CLI (via the inspector socket or, today, mtime polling).
2. Decode and parse the new bytecode bundle.
3. Walk the new bundle's HMR-shape annotations; build a map of identity → (new function body, new structural hash).
4. Wait for the current frame's post-layout to settle. Block the input lane from starting.
5. In the hmr-quiesce lane: for each identity in the running graph:
   - If the new bundle has it with matching hash → replace the function body in the closure-capture cell of the running reactive node. Mark the node dirty (so the next render re-runs against the new body).
   - If the new bundle has it with different hash → tear down the reactive node and its scope-graph attachments. Schedule a fresh-mount in the same parent. Lose state for that subtree only.
   - If the new bundle has lost it → tear down. Lose state for that subtree only.
6. For new identities in the new bundle that were never in the running graph → wait for them to be reached by their parent's render. Don't pre-mount.
7. Release the input lane. The next frame proceeds with the new bodies in place.

Step 4 is the load-bearing one. Without "wait for post-layout to settle, block input," the swap can race a click handler or a layout-driven effect. With it, the swap is atomic from the user's perspective: between two frames, all changed function bodies are now their new versions, and the next render against them produces the new pixels.

The whole protocol depends on the scheduler having a known boundary at which all current work is quiesced. This is `08-framework-layer/lane-aware-scheduler.md`'s reason for being lane-aware — without lanes, "wait for current work to settle" means "promise nothing." With lanes, the boundary is precise.

## What lives in the kernel vs the bundle

Reactive HMR is split between the build pipeline (which emits the annotations and the structural hash), the bundle (which carries the new function bodies in QuickJS bytecode form), and the kernel-side HMR runtime (which performs the swap).

The kernel-side runtime is around 800–1500 LOC of TypeScript shipped as part of the dev-mode entrypoint of the framework. In release builds it is stripped — production apps don't need a swap protocol; their bundle never changes after install. The strip is the same mechanism that strips the developer-mode error overlay (`01-cli/dev-loop.md`).

The bundle's HMR annotations are emitted by the DSL pass as JSDoc-style comment annotations preserved through bytecode. QuickJS's bytecode format supports source-position metadata; the HMR shape hash piggybacks on that channel. The cost in bundle size: ~24 bytes per component (16 hex chars for the hash plus a few bytes of framing). On a 200-component project: ~5 KB. Trivial.

In production builds the annotations are stripped at the bytecode-emit step. The release `.qbc.zst` is unaffected.

## Cost and latency budget

Per-save end-to-end with reactive HMR landed:

| Phase | Cost |
|---|---|
| File-watch debounce | 50 ms |
| Pipeline (warm cache, one file changed) | 30–50 ms |
| Bundle compose + bytecode + LZ4 | ~100–200 ms (today's number; not yet incremental) |
| Kernel: receive + parse bytecode | ~5 ms |
| Kernel: HMR walk + swap | ~5–15 ms |
| Kernel: render dirty subtree | ~5–15 ms (one frame) |
| **Total save → visible change with state preserved** | **~200–340 ms** |

The dominant cost is the bytecode compose step (~100–200 ms), not the HMR swap itself (~5–15 ms). If `incremental-graph.md`'s "bundle-level incremental" land — only changed module bodies are re-emitted, not the whole bundle — the bundle compose drops to ~30 ms and the end-to-end falls to ~120 ms. That's the v1.x target; v1.0 is happy at ~250 ms.

Without reactive HMR (today's pipeline + a state-preserving swap that doesn't exist), the same edit takes ~200 ms but with full state loss. The user-visible win of HMR is not the latency cut — it's the state preservation. Latency-wise we're already in the same bracket.

## What gets swapped, in code terms

The swap operates on the closure cell that captures the function body. Solid (and the Char extensions on top) compile a component declaration into something close to:

```ts
const ProductCard = function ProductCard(props) {
  // body
};
__hmrRegister("./screens/Products.tsx#ProductCard", ProductCard, "7a3f9c1b...");
```

The `__hmrRegister` call gives the runtime a handle to the function reference. On a swap, the runtime replaces the function body in the closure cell — concretely, by reassigning the `ProductCard` binding in the module record (which Solid's reactive graph holds via the registered handle, not via direct closure capture).

The reactive graph itself is unchanged. The signal `count`, the memo `total`, the effects, the scope-graph attachments — all of them are owned by the reactive node, which lives in the framework's heap, not in the function body. The function body's only role is to *describe* the reactive node's shape; once the node is built, the body is not consulted again until the next render. Replacing the body is replacing a description; the described thing keeps existing.

The next render against the new body re-runs the JSX construction and the effect declarations. If the body's behaviour-relative-to-signals is unchanged (signal A is still read in the same JSX expression, effect B still depends on the same set of signals), the reactive node's structure stays the same. If the body now reads a signal it didn't before, Solid's reactive graph notices the new dependency on the next read. If the body removes a signal read, the corresponding edge atrophies and gets cleaned up. This is the same machinery Solid uses for any re-render; HMR just borrows it.

What can't be re-borrowed: a body that introduces a *new* `createSignal` that wasn't there before. The new signal has no prior value; the reactive graph would have to fabricate one. Rather than fabricate, the structural hash includes the signal subscription shape and the component falls to level 3 (subtree remount with fresh state). The user sees: their scroll position holds, their parent components stay live, but this one component re-mounts. Acceptable.

## Worker function HMR

`workerFn(...)` declarations get their own HMR path. Worker bodies are dispatched off the UI thread to the engine thread; they don't have signal subscriptions to preserve, but they do have message channel registrations, free-variable analysis state, and possibly in-flight invocations.

On a worker body change:

- Free-variable hash matches: swap the worker body in-place. In-flight invocations finish on the old body; new invocations land on the new. ~10 ms.
- Free-variable hash mismatches: tear down the worker channel, log a warning, fall back to module swap. The user's UI thread sees the next call attempt fail with `WorkerReplaced`; idiomatic code retries.

The worker boundary check (`06-dsl/worker-boundary-analysis.md`) is what determines free-variable hash equivalence. If the worker captured a UI-thread signal in its source, the swap path is the same as the type-changed path: forced module swap.

## Native binding HMR

`nativeSignal(...)` and `onEvent(...)` calls reference plugin-side signals and events. The plugin is a `.dll`/`.so`/`.dylib` that doesn't get hot-reloaded by this pipeline (`03-plugin-system/hot-reload.md` is a separate concern). What this pipeline does have to handle is when a *component* edits its set of `nativeSignal`/`onEvent` calls — adding or removing a binding to a plugin signal.

Adding a binding: the component re-mounts (its structural hash changes; it gains a new edge to a plugin signal). Removing a binding: same. Renaming the channel name: same.

The plugin-side state isn't touched. If the component used to subscribe to `sysinfo::cpu_usage` and now subscribes to `sysinfo::memory_usage`, the plugin sees an unsubscribe followed by a subscribe — normal lifecycle. The component's own signal value resets (because the structural hash changed). This is the right behaviour: the component is a different thing now.

## Failure modes

- **Bundle parse error mid-swap.** The kernel can't decode the new bundle. Don't swap; keep the running bundle. Log an error to the dev banner; don't paint the new bytes. The user sees their app keep working with the old bytes; the terminal shows the error and a remediation hint.
- **Hash collision.** BLAKE3-truncated structural hash collides between two semantically different shapes. The kernel swaps on apparent match; the next render fails or behaves incorrectly. Mitigation: 128-bit truncated hash gives ~2^64 collision resistance, and component shapes are small inputs — collision in practice is well below the cosmic-ray flip probability. We don't add a content-comparison check on match.
- **The framework's reactive node has external references the bundle isn't aware of.** A long-lived effect's closure captured a reference to a `Date.now()` fixed at first mount; on body swap, the captured value is stale. Acceptable — the user sees the stale value once and then the next signal read updates it. Document this in the HMR caveats.
- **A component's children try to render with an old prop shape against a new parent.** The parent's structural hash changed (the prop shape changed), so the parent re-mounts; children re-mount with fresh state. The intermediate frame might transiently render against an inconsistent prop set; the lane-aware scheduler's quiesce step prevents this by completing the swap before any render lane runs.
- **Module-level side effects re-run.** A module-top-level `console.log("loaded")` runs every time the module is swapped. We accept this — it's a dev-mode-only annoyance, and stripping side-effect detection from module swaps would require expensive analysis. Document in the dev caveats: "side effects at module top-level are not preserved across HMR; put them in lifecycle hooks."
- **The user edits a file faster than the pipeline can produce the bundle.** The CLI debounces saves at 50 ms; the pipeline serialises rebuilds. If a second save lands while the first is mid-build, the pipeline cancels the in-progress build and starts the new one. The kernel sees only the latest bundle. No queueing of stale builds.

## Property tests and verification

In CI, the HMR system is property-tested on a small kitchen-sink fixture:

1. **Body change preserves signals.** Mount a component with `createSignal(42)`; swap the body to one that reads the signal differently; assert the post-swap signal value is still 42.
2. **Adding a signal causes remount.** Mount a component; swap the body to one with an extra `createSignal`; assert the component remounts (signal value resets to fresh initial).
3. **Subtree remount preserves siblings.** Mount A→{B,C}; change B's structural hash; assert C's signals survive the swap.
4. **Swap atomicity.** Trigger a swap during a synthetic input event; assert the input event handler runs against either the old body or the new body, not a mix.
5. **Unknown identity is fresh-mount.** A component that didn't exist in the old bundle appears in the new one; assert it fresh-mounts when reached.
6. **Lost identity is tear-down.** A component in the old bundle is gone in the new one; assert its reactive node is torn down without leaks.
7. **Worker swap preserves in-flight calls.** Issue a worker call; swap the worker body before the reply; assert the reply lands without error.

Vite's HMR test suite is the precedent for this kind of testing; we run a smaller version against the kitchen-sink demo and a handful of fixture apps.

## What ships when

- **v0.5**: structural hash emission in the DSL pass; HMR annotations in the bundle; module-level swap on save (no body-level swap yet). State is lost across saves; no win over today.
- **v1.0**: body-level swap landing in the hmr-quiesce lane; structural hash matching; subtree-remount fallback; property tests in CI. **This is the ship — state preserved across the common edit.**
- **v1.1**: worker function HMR; better diagnostic ("we just remounted X because its hash changed; here's what changed").
- **v1.x**: developer-controllable HMR boundaries (`@hmr-keep-state` annotation forces preservation across hash mismatches; `@hmr-always-remount` forces fresh state). Esoteric; useful for animation components.

## Why the lane-aware scheduler is a hard prereq

The scheduler's lane structure is what makes "swap atomically between two frames" a precise statement. Without lanes, the swap competes with input handlers, layout effects, derived signal cascades, and arbitrary `setTimeout` callbacks. Vite's web HMR gets away with it because the browser is the scheduler — DOM mutations are atomic from the JS thread's perspective and the browser handles input dispatch on its own schedule. We don't have a browser. The kernel's scheduler is what we built; the swap has to land where the scheduler says it can.

`08-framework-layer/lane-aware-scheduler.md` is therefore a hard prereq for the level-1 (body-swap) path. Without it, we ship level-2 only (module swap) and the state-preservation pitch is weaker. With it, the level-1 path is sound.

The CLI-2 epic in the source material (`_archive/00-triage-synthesis.md§CLI-2`) explicitly bundles "worker pool + signature-based incremental graph + reactive HMR" together because the dependencies between the three are tight enough that splitting them produces no shippable intermediate. Reactive HMR depends on signature-based invalidation (so the swap knows what changed), the lane-aware scheduler (so the swap has a boundary), and a framework that exposes a reactive node identity (so the swap has a target). All three have to be in place; the actual HMR runtime is the smallest piece (1500 LOC).

## What v1.0 success looks like

A developer runs `carbon dev`. They open a screen showing 50 product cards, each with their own `expanded` signal, scroll halfway down the list, and click "Edit details" on card #23. They see the form with their typed-in description. They switch to their editor, adjust the colour of the card border in `ProductCard.tsx`, save. Within 250 ms the new colour appears in the running window. Their scroll position is unchanged. Card #23's edit form is still open with their description still typed in. Cards #1–22 and #24–50 still have their `expanded` state. Nothing reset.

That experience — a save that doesn't take state away — is the entire pitch of this file. It's the difference between developer-tool culture's "I save and refind my place" and Flutter-class hot reload's "I save and continue."

## Open sub-questions

1. **Identity for inline anonymous components.** A component like `<For each={items}>{(item) => <Inner item={item} />}</For>` declares an anonymous component inline. What's its identity? A positional path (`./screens/Products.tsx#ProductList$For$0`) is workable but fragile to JSX reordering. Investigate using the surrounding component plus a content-derived suffix.
2. **HMR on edits that cross module boundaries.** Today the pipeline rebuilds on file change; a refactor that moves a function from `A.tsx` to `B.tsx` produces two changed files, two structural hash changes, and a tear-down of all consumers. Could we detect "moved unchanged" and treat it as a non-event? Probably not worth the analysis cost; rare edit shape.
3. **HMR for plugin-side signals.** When a plugin reloads (`03-plugin-system/hot-reload.md`), do existing `nativeSignal` subscribers see a tear-down + re-subscribe, or does the kernel hide the reload from the JS side? Today: tear-down + re-subscribe. Could be hidden if plugin-side state is opaque enough. Defer.
4. **Visual indicator of HMR level.** Show the user which level fired (body swap, module swap, subtree remount, full reload)? Tasteful: a small dev-banner toast for level ≥ 3 only ("ProductCard remounted: signal shape changed"). Cluttered if shown for every level-1 save.
5. **HMR turn-off knob.** A user with a complex animation that's hard to test mid-flight wants to *prevent* HMR from interrupting it. `--no-hmr` flag forces full-reload-only behaviour. Useful in narrow cases; trivial to add.
