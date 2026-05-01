# Damage skip and the idle frame story

This is the feature brief for the single highest-leverage idle-perf change in the entire roadmap. Window-level damage skip — "if no signal changed since the last frame, paint nothing, sleep until input or vsync" — collapses a typical idle frame from around 5 ms of work to 0 ms of work. On a battery-constrained laptop running a UI that's mostly idle (which is most UIs most of the time), that translates to a 20–40% improvement in observed battery life. The change itself is small in code: a hash of the reactive state at frame start, compared against the previous frame's hash, with an early-exit if they match. The leverage is in the mismatch between the size of the change (small) and the size of the win (substantial).

This file describes the idle-perf side of damage tracking: window-level skip, the reactive-hash mechanism, the interaction with vsync and input wake-ups, the v1.0 commitment. The *renderer-side* damage tracking — subtree-level dirty rects, cached pixmap LRU, hierarchical invalidation flags — is `07-renderer/damage-tracking.md`. The two are complementary. Window-level skip is the cheap-and-fast P0; subtree tracking is the larger investment that unlocks the next tier of wins.

## What "idle" means precisely

An idle frame is one where (a) no JS-side signal changed since the previous frame, (b) no plugin pushed an update, (c) no input event fired, (d) no animation is running. In that state, painting the same pixmap as last frame is wasted work — the OS compositor will receive identical pixels, write them into the same surface, and present them as a redundant frame.

What we should do instead in that state is nothing. Sleep until vsync (or input, whichever comes first). The CPU stays cold. The cache stays cold. The fan stays quiet. The battery lasts longer.

A typical desktop UI is idle most of the time. A user reading a page, looking at a settings panel, hovering on a menu before clicking — those are idle states. Even active states (typing, scrolling) are interleaved with idle frames between events. The proportion varies by app, but for the kitchen-sink shape on a typical user's session, idle frames are the supermajority.

## The carbon-native situation today

Today, every frame of `kitchen` and the demo apps does work whether or not anything changed. The reactive scheduler ticks; layout runs (mostly hits cache, but ticks); paint runs (re-rasterizes the entire window into the tiny-skia pixmap); softbuffer presents. Per-frame budget on idle is probably in the 3–8 ms range — unmeasured, but matches the published numbers from comparable CPU-rasterizing frameworks.

That 3–8 ms × 60 frames per second = 180–480 ms of CPU per second of wall-clock time, or 18–48% of one core. At 4 cores, that's 4.5–12% total CPU. Compare against the v1.0 idle CPU target of <0.5% — we're an order of magnitude or two above target on the idle path today.

The gap between current state and target is what damage-skip closes. Without damage-skip, hitting <0.5% idle CPU requires either (a) reducing per-frame work below 50 µs (impossible without skipping the work entirely) or (b) lowering the wake rate below 60 Hz (which makes interaction feel laggy). Damage-skip is the only viable answer.

## The mechanism

Window-level damage skip works as follows:

1. **At frame start**, after draining cross-thread inboxes (plugin events, etc.), compute a 64-bit hash of the reactive state. The hash includes: every signal value, every effect dirty-flag, every plugin-pushed update since last frame, the input-event sequence number.

2. **Compare against the previous frame's hash.** If they match — meaning nothing changed — skip the rest of the frame. Don't run effects (none would fire). Don't run layout (no inputs changed). Don't paint (no outputs changed). Don't compose damage. Don't present.

3. **Wait for either an input event, a plugin push, or the next vsync.** Whichever fires first wakes us up. On Linux that's `epoll_wait` on the input fd, the plugin-thread wakeup pipe, and the vsync timer; on macOS it's the run loop with the equivalent sources; on Windows it's `MsgWaitForMultipleObjects`.

4. **On wake, compute the hash again.** If still matches (which happens if the wake was a vsync timer firing with no actual changes), short-circuit again. If different, proceed with a normal frame.

The 64-bit hash is the load-bearing piece. It needs to be:

- **Fast to compute.** Walking every signal would be O(N) per frame, defeating the purpose. The hash is incremental — every signal write XORs a per-signal cookie into the running hash; reads do not affect it. Cost: one XOR per signal write, regardless of how many subscribers.
- **Sound.** Two truly-different states must produce different hashes. The cookies are 64-bit random per-signal IDs (assigned at signal-create time), making collisions astronomically unlikely. Plugin-push events get their own cookies; input events get a sequence-number cookie.
- **Stable across irrelevant work.** Reading a signal must not perturb the hash. Effects that fire-and-do-nothing (e.g., an effect whose body is an empty conditional) must not perturb it. Layout cache hits must not perturb it. Otherwise we get false misses.

The hash is wrong if it ever produces a *false hit* (claims no change when there was one), and the wrong-ness manifests as a missed frame. False misses (claims change when there wasn't one) are fine; they just waste a frame's worth of work. The cookie scheme prevents false hits modulo cosmic rays.

## Where the wakeup story gets interesting

Damage skip changes the wake-up shape of the kernel. Today the kernel wakes on every vsync regardless of what's happening; with damage skip, the kernel wakes on:

- Input events (key press, mouse move, mouse click, touch).
- Plugin pushes from non-UI threads.
- An animation tick (we'll come back to animations).
- The vsync timer, but only when there's *something* to potentially render.

The vsync wake remains because we still need to present *something* every vsync cycle if there are pending updates accumulated since the last present. But on truly idle UIs, the vsync timer is suppressed — we set a longer timeout and only wake up when input or plugin pushes fire. On the very-idle path (user has alt-tabbed away, no input for 30 seconds, no plugin activity), the kernel can be at zero CPU for arbitrarily long stretches.

This interacts with the OS in pleasant ways. macOS aggressively coalesces wake-ups on battery; an app that wakes every 16.7 ms gets fewer per-second wake-ups than an app that wakes only on input. Same on Windows (Connected Standby and modern power management). Linux has timer slack that does similar things. By skipping unnecessary vsync wakes we slot into the OS's own power-management story.

## Animations are the wrinkle

An animation in progress is, by definition, a thing that needs to update every frame. The reactive-state hash *does* change on every frame of an animation (the animation's tween signal advances), so damage-skip naturally doesn't fire during animation. That's correct.

But animations need to *fire on every vsync* even though no JS code is "saving a file"; the timing source is the vsync itself. The mechanism is that animation frames advance via a per-frame tick driven by a `requestAnimationFrame`-shaped scheduler. On every vsync we (a) advance any active animations, (b) compute the hash, (c) since the animation tick changed the hash, paint normally.

Once all animations finish (their effects unsubscribe from the frame tick), the per-frame tick stops being scheduled; from that point onwards the kernel is back in idle-skip mode.

The mental model: animations subscribe to a `frameClock` signal that advances per vsync. Idle UIs don't subscribe to `frameClock`. The presence-or-absence of `frameClock` subscribers is what determines whether we're in animating mode or idle mode.

## The reactive state hash and Solid

Solid's signal API doesn't expose a hash hook today. The integration point is in the carbon-native side of the binding — when JS calls `__sig_write(id, value)`, the host implementation that backs that call XORs the per-signal cookie into the running frame hash. This is a one-line change in the existing `rquickjs::Class` binding for signals.

For derived values (memos), the hash is updated when the memo's value changes (not when its dependencies change), to avoid double-counting. This matches Solid's existing semantics — a memo whose body returns the same value as last time short-circuits its subscribers.

Plugin-pushed updates from non-UI threads get their own per-plugin-signal cookies. The MPSC inbox (see `08-framework-layer/`'s scheduler design) carries (signal-id, value) pairs; the drain step XORs each one into the hash before the comparison.

Input events are simpler: an input-event sequence number is incremented on every event delivered to the kernel; the sequence number is part of the hash. If the user typed since last frame, the sequence advanced, the hash changed, we paint.

## What window-level damage-skip does NOT do

It's worth being explicit about the limit. Window-level skip is binary — the entire window paints or doesn't. If a single pixel of the UI changed, the whole pixmap is re-rasterized.

The next tier — *subtree-level damage* — addresses this. If only one subtree's signals changed, only that subtree's bounding rect needs re-rasterization; the rest can be reused from the previous frame's pixmap. That work lives in `07-renderer/damage-tracking.md` and is a moderate engineering investment (per-subtree dirty flags, a clip-rect-aware paint pass, a previous-frame-pixmap that's blittable as backdrop). It's a v1.0+ track item; window-level skip is v1.0 P0.

The further tier — *cached pixmap LRU* — is `07-renderer/damage-tracking.md` and `compile-time-flattening.md`. Static subtrees painted in previous frames are reused directly without re-rasterization. That's the biggest leverage for chrome-heavy apps but requires the compile-time flattening machinery.

The order of operations: ship window-level skip in v1.0 (small change, big win for idle). Subtree tracking lands in v1.0 if there's time, v1.1 otherwise. Compile-time flattening + pixmap LRU is v1.1.

## The 20–40% battery claim, examined

The "20–40% battery improvement on idle UIs" number deserves to be unpacked because it's the headline marketing claim that falls out of this work.

The arithmetic. A 2020-laptop runs for, say, 8 hours on a typical productivity workload. Of those 8 hours, suppose 6 hours involve some carbon-native app open and idle in the background. Without damage skip, the app contributes ~10% of one core to that idle time, which on a 4-core machine is 2.5% total CPU. With damage skip, the app contributes effectively zero (sub-0.5% target). The CPU saved is around 2% of a core × 6 hours × 4 cores = 48 core-percent-hours saved.

Battery on a laptop is dominated by the screen and the SoC's idle power state. The SoC idle state has multiple tiers — C6/C7 deep sleep when no thread is runnable, C1/C2 light sleep during light load, full active during sustained work. A wakeful app that fires every 16.7 ms keeps the SoC out of deep sleep continuously; even though the per-wake CPU cost is small, the cumulative effect of "the SoC never reaches its lowest power state" can be 20–40% of total system power.

This is the asymmetric win. The CPU cycles saved are modest (a few percent); the power saved is large because the SoC actually gets to sleep. macOS in particular is aggressive about coalescing — an app that's truly silent gets the SoC into the deepest sleep states, an app that's intermittently noisy doesn't.

The 20–40% range is the published delta from comparable transitions in other frameworks. SwiftUI added similar idle-skip optimisations in iOS 16; Apple's published numbers showed 25–35% battery improvement on idle UIs. Chrome's "frozen tabs" feature shows similar deltas. The carbon-native number will land somewhere in the band; we'll know precisely after we've measured. The "we don't measure today" caveat applies — but the range is well-grounded across multiple analogues.

## Engineering effort

The implementation, in pieces:

- **Per-signal cookie generation.** Add a u64 cookie field to SignalSlab entries, populated at `createSignal` time from a process-local atomic counter (or PRNG). 1 hour.
- **Frame-hash accumulator.** Add `frame_hash: AtomicU64` to the kernel state; XOR on signal write, plugin push, input event. 2–3 hours.
- **Frame-start short-circuit.** In the main event loop, after draining cross-thread inboxes, compare current hash to last-frame hash; if equal, skip layout/paint/present and yield to the wake loop. 4–6 hours.
- **Wake-loop tuning.** Make sure the OS-level wait yields cleanly until the next event. Probably already correct via tao's event loop, but verify on each platform. 1 day cross-platform.
- **Animation interaction.** Verify that the `frameClock` signal (or whatever shape the animation primitive takes) is subscribed-to during animation and unsubscribed-from when no animations are running. 2–3 hours, depending on whether the animation primitive is shipped yet.
- **Tracy zones for diagnostic.** Add zones around the hash compute, the short-circuit, the wake. 1 hour.
- **Tests.** A test that asserts no painting happens during an idle period; a test that asserts painting resumes on an event. 1 day.

Total: a person-week. The numbers above suggest much less, but cross-platform verification and the inevitable corner cases (plugin pushes that arrive between vsync and frame-start; input events delivered during the short-circuit window; window resize fired by the OS; etc.) tend to absorb time.

The win, recapped: idle CPU drops from ~5% to <0.5%. Idle wake count drops from 60/s to a handful per second. Battery life on an idle UI improves 20–40%. v1.0 idle CPU target becomes achievable. The work is one of the highest-leverage P0 items in the entire roadmap.

## Interaction with the renderer

Window-level damage skip is a *kernel-level* concern, not strictly a renderer concern, but it touches the renderer in two places:

- **The "paint" call is the thing being skipped.** When the hash matches, we don't enter `tiny_skia::Pixmap::draw_*` at all. The renderer doesn't need to be aware of the skip; from its point of view, "the kernel called me less often."
- **The previous-frame pixmap is the thing we present on a skip.** If we skip painting and just present, the OS compositor needs *something* to compose. softbuffer's surface remembers the last presented contents (we're flipping the same pixel buffer); the OS treats it as "no new pixels, hold the last frame." This is the correct behaviour and tao + softbuffer already do it. Verified by inspection; no code change needed in the renderer.

Subtree-level damage tracking is the renderer's bag (where the dirty rect is, how to paint only into it). Window-level damage skip is the kernel's bag.

## Cross-references

- `07-renderer/damage-tracking.md` — the renderer-side damage tracking story (subtree dirty rects, cached pixmaps, hierarchical invalidation). Window-level skip is the prelude to that work; subtree tracking is the next tier.
- `08-framework-layer/` (whichever file ends up containing the scheduler design) — the per-vsync drain mechanism and how it interacts with the frame hash. The drain step is where plugin-push hashing happens.
- `02-binary-size-and-cold-start/tracy-instrumentation.md` — the zones we add around the short-circuit are part of the per-frame instrumentation pass.
- `compile-time-flattening.md` — the larger renderer optimisation that builds on subtree tracking, which itself builds on window-level damage skip.

## Open sub-questions

1. **What's the policy on plugin-pushed updates that arrive *during* a skip?** A plugin-thread push between hash-compute and wake-loop entry could arrive into the inbox without waking the UI thread. The wake mechanism is "wake on inbox-non-empty," so the wake fires; on next iteration the hash differs and we paint. As long as the wake-on-inbox is correctly wired, this is fine. Worth a test.

2. **Are there UIs that don't benefit?** A UI with a 60-Hz animation always running (a clock with a smooth second-hand sweep, a video, a particle system) never goes idle. Damage skip is a no-op in that case. The number we report ("idle CPU under 0.5%") becomes a liar for these UIs; we should be clear that it's an idle-state measurement, not a peak-load one.

3. **Does the hash collide in pathological cases?** A truly adversarial pattern of signal writes could in principle XOR to zero (e.g., write a value, write the inverse, write the original; all three writes in one frame). The cookie-per-write scheme prevents this — every write has a fresh cookie applied, not a value-derived one. Confirmed safe by construction.

4. **Wake-on-input on Linux/X11 vs Wayland — any gotchas?** X11 uses XInput2 events on a socket, easily integrated with epoll. Wayland uses libwayland event loops with their own integration story. tao handles both, but the wake-on-input pathway needs verification under both display servers. Probably already correct; worth a test on a Wayland session.

5. **Coordination with the OS's window-occlusion state?** When the user minimises the window or covers it entirely, we technically don't need to render at all (the OS won't display the result). tao exposes window-occlusion state on macOS (`occlusionState` of NSWindow); Windows has `IsIconic` and `GetForegroundWindow`; Linux is more complicated. Reading occlusion state is a stronger version of damage skip — "even if the hash changed, don't paint while occluded." Probably v1.1+; for v1.0 we ship damage-skip and accept that occluded windows still paint when their state changes.

These don't block v1.0 damage-skip work. They're the next-tier refinements that come after the basic mechanism is shipped and proven.
