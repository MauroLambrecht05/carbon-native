# The tutorial

The tutorial is the centerpiece of this epic. It is the document on which the two-hour target lives or dies. It is what a developer evaluating carbon-native actually reads. If everything else in this folder ships and the tutorial is mediocre, carbon-native's adoption stalls. If everything else slips and the tutorial is great, we still get adopters — they'll forgive a missing CLI flag and a placeholder page if the on-ramp feels good.

This brief covers what the tutorial does, page by page, what its load-bearing pedagogical principles are, what the final app actually is, how it gets tested, and what the open questions are about its shape.

## What good looks like

The bar is set by a small handful of recent tutorials that genuinely changed how their frameworks were perceived: Vue's tutorial, SolidStart's tutorial, Tauri's "Quick Start" plus their "Distributing" guide if you sequence them together, Astro's "Build a Blog" tutorial, Rust's "The Book" (longer form but the same shape). What they share is that someone who has never used the tool can sit down with the tutorial open in one window and an editor open in another, and produce something that works, and end up understanding *why* it works, not just what they typed.

The anti-pattern, present in approximately every framework's first-version docs, is the **incremental code-dump tutorial**: page one says "type this," page two says "now type this," and at the end the developer has 200 lines of code they don't understand and a working app they couldn't modify. The signal of this anti-pattern is that the tutorial reads like a transcript of someone watching over the developer's shoulder and saying "now do this." It teaches typing. It does not teach the framework.

The opposite, which we are aiming for, has each page **land one concept** and demonstrate it through code that the developer writes. The code grows across pages but is never huge. By the end, the developer understands what each part of their app does, not just where it goes. The Vue tutorial is the gold standard at this; SolidStart is close behind; Astro's blog tutorial is good in this dimension but a bit thinner on conceptual depth.

The other anti-pattern is the **toy app**: a counter, a todo list, a "hello world." These are fine for the first two pages but they don't teach anything about real desktop development — file system access, windows, plugins, signing, distribution. The carbon-native tutorial deliberately ends with a real app that touches the parts of the framework a real desktop developer would touch.

## The sample app

The tutorial builds a **clipboard history viewer**. A small app that keeps a rolling history of recent clipboard contents, lets the user search it, and lets them paste any historical entry back into the clipboard. Each entry has a timestamp; entries are persisted to disk so the history survives restarts; old entries can be pinned so they don't roll off; the user can clear the history with a button. There's a small system tray icon (on platforms that support trays) so the app stays out of the way.

I picked this app for several reasons. It's *useful* — many developers actually want a clipboard history tool, so they're building something they'd plausibly install. It exercises a handful of the framework's important surfaces — JSX rendering, signals, the clipboard plugin, file system persistence, system tray integration — without being so complicated that the tutorial doubles as a software engineering course. It's *bounded* — by page eight there is nothing left to add to the app, which is the right shape for a tutorial. And it's *not a toy* — the developer who finishes the tutorial has a working clipboard tool they can use, not a trivially-disposable counter.

Alternatives I considered: a Pomodoro timer (too small, doesn't exercise plugins), a markdown previewer (forces us to deal with a markdown library which is its own rabbit hole), a JSON formatter (functional but boring, and the UI is mostly a textarea), a small chat client (too big, too much network, too much auth), a regex tester (similar problem to the JSON formatter). The clipboard history viewer is the sweet spot.

## The 10-page structure

Each page is roughly 1500–2500 words of prose plus the code samples. Reading time per page is 8–15 minutes; total reading + typing time across the tutorial is the two-hour target. The pages have a strict editorial constraint: each one lands **exactly one** load-bearing concept, plus zero or one supporting subtopics. If a page's outline can't fit on a Post-it note, it's two pages.

### Page 1: Hello, carbon

What this page lands: **the dev loop**. The developer installs carbon (one command), runs `carbon create`, picks the `with-plugin` template, runs `carbon dev`, and sees a window with their name in it. They edit the file, see the change live, and have an "oh, this is the workflow" moment.

The page is deliberately simple. It does not yet introduce signals, components, capabilities, or anything else. The reader's takeaway is "I can edit, I can see the change, I am set up." That's the whole point of page one.

Time on page: about 10 minutes including the install. Most of the time is the install, which we cannot fully eliminate (downloading and decompressing a ~12 MB CLI binary takes some time on slow connections). We can optimize: provide a curl-installer that prints progress, ensure the very first `carbon dev` invocation feels fast (no spinner-on-a-spinner), and ensure the dev banner that prints when the window opens has the project name, port (if applicable), and a clear "press Ctrl+C to stop" hint.

### Page 2: JSX and signals

What this page lands: **the reactivity model**. The developer writes their first component, introduces a signal, sees the framework re-render the parts that changed. We use a tiny inline example — a counter, briefly — but only as a vehicle for showing what `createSignal` does and how JSX expressions read it.

We avoid the trap of spending the whole page on the counter. By the page's halfway point we're already back on the clipboard app's shell — a window with a placeholder list and a search box, both stub-driven by signals that don't yet have real data behind them.

The conceptual takeaway is: **signals are values that a component reads; when the value changes, the component re-renders just enough**. Solid's docs explain this well; we paraphrase, in our own voice, with our own examples. We do not link out to Solid's docs from inside the tutorial — a developer following along should not need to leave to understand what they're doing — but we acknowledge in a footnote that Solid is the underlying reactive system.

### Page 3: Components and props

What this page lands: **composition**. The developer builds a `<HistoryEntry>` component that takes an entry as a prop and renders it. They build a `<HistoryList>` that maps over an array of entries and renders many `<HistoryEntry>`s. The mental model — "components are functions, props are arguments, the framework does the rest" — gets stated explicitly.

This is the page that gets the developer comfortable with carbon-native's flavor of JSX. The flavor is mostly Solid-shaped (no virtual DOM, props are reactive, `<For>` for lists), but with a few carbon-native-specific intrinsics that we introduce when they appear (`<Window>`, `<Pane>`, `<Text>`, etc., depending on the stdlib's component decisions in `11-stdlib/`).

We deliberately don't introduce styling yet on this page. The components are unstyled but the layout is sane (default theme handles spacing and typography acceptably). Styling comes on page four.

### Page 4: Layout and styling

What this page lands: **how layout and styling work without CSS**. carbon-native has no DOM and therefore no CSS-in-the-traditional-sense. We have a Taffy-based flexbox layout system and a CSS-shaped property API on each component. The developer learns the small subset they need: flex direction, gap, padding, color, font.

This page is potentially boring if we let it become a property catalog. We don't. We show the developer the small handful of properties they need to make their clipboard list look acceptable, then move on. The full property reference is one click away in the CLI Reference / Component Reference (depending on `11-stdlib/`'s decisions). The tutorial does not double as the reference.

The conceptual hook on this page is: **the layout system is flex, the styling is property-based, your habits from CSS mostly transfer with caveats**. We name the caveats (no cascading, no `!important`, no media queries — though there are responsive primitives) so the developer doesn't trip over a CSS-shaped expectation later.

### Page 5: Persistence with a plugin

What this page lands: **plugins and capabilities**. The developer adds the file-system plugin to their `carbon.toml`, declares a capability (`fs.read` and `fs.write` scoped to a specific path), runs `carbon dev` again, and sees the capability declaration land in their lockfile. They write a few lines that read and write the clipboard history JSON file to disk.

This is the page that introduces the security model. We're explicit about what the capability declaration does (it scopes the plugin's filesystem access to the one path we name), why it exists (so a code reviewer can see the surface in a PR diff), and what happens if you try to access something you didn't declare (the call fails with a clear error). The "Compared to Tauri" comparison shows up naturally here in a sidebar: Tauri has a similar capability model; ours generates the lockfile from the source rather than asking the developer to maintain it. The point isn't "we're better"; it's "you may have seen this pattern in Tauri, ours has a similar shape with one difference."

### Page 6: The clipboard plugin

What this page lands: **plugin call patterns**. The developer adds the clipboard plugin, declares the `clipboard.read` and `clipboard.write` capabilities, and writes the code that polls the clipboard for changes (or subscribes to clipboard-change events, depending on the plugin's surface) and updates a signal when the contents change. They wire the existing `<HistoryList>` to the signal, and now they have a working clipboard history viewer in dev mode.

This is the page where the app first feels real. The developer copies something in another window, switches back, and sees it appear in their app. There's a real "oh, this works" moment. The page's pacing should make space for that — explicit instruction to try it, an expected screenshot showing a few entries.

The conceptual takeaway is: **plugins are how you reach the OS. The pattern is: declare capability, import binding, call function, signal updates the UI**. Once a developer has done this once, the others are the same.

### Page 7: System tray

What this page lands: **a second plugin, and the multi-surface app shape**. Adding the system tray plugin is parallel work to page six but shows that the same pattern applies to wildly different OS APIs. The developer adds the tray plugin, declares the `os.tray` capability, and writes code to show a small icon in the system tray with a menu (Show, Clear History, Quit).

The takeaway here is meta: **the framework's job is to make all OS integration feel like the same shape**. The clipboard plugin and the tray plugin look different, but the pattern of using them is identical: capability + import + call. This is what makes carbon-native a *framework* rather than a collection of bindings.

This page is also the right place to mention plugins-we-don't-have. There is no built-in PDF viewer plugin, for example. We mention this so the developer's expectations are calibrated: the plugin set is finite, third-party plugins exist, and writing your own is an option (with a pointer to the Plugin Author Guide).

### Page 8: Production build

What this page lands: **`carbon build`**. The developer stops `carbon dev`, runs `carbon build`, and produces a release artifact. We explain what's in the artifact (the kernel binary, the bundle of compiled JS, the bundled plugins, the capability lockfile), where it lives in the project (`dist/`), and why a release build is meaningfully different from a dev build (smaller, faster startup, no inspector, no HMR machinery).

This is the page that introduces the idea that the developer's job has two phases: development and shipping. The tutorial up to here was about development. The remaining two pages are about shipping.

The page also covers `carbon doctor`, run for the first time. The developer has by this point done everything they need to do for a development project; running `doctor` here verifies that they have the additional tooling for the next two pages — code-signing certificates, notarization tools (on macOS), WiX/NSIS (on Windows), or `dpkg`/`appimagetool` (on Linux). Doctor's output tells them what's missing and links to remediation.

This is also where the OS-specific branch begins. From here on, the macOS reader, the Windows reader, and the Linux reader are reading slightly different content. We use Astro's content variants to handle this without making the page structure ugly.

### Page 9: Code signing

What this page lands: **signing**. The developer obtains a code-signing certificate (Apple Developer ID on macOS, an Authenticode certificate on Windows, an OpenPGP key on Linux), configures it in their environment, and runs `carbon signer sign` (or whichever the verb shape ends up being per `01-cli/signer-and-publish.md`).

This is the page that's hardest to get right and most valuable when we do. Code signing is universally painful. Apple's notarization requires an Apple Developer Program membership ($99/year) and produces opaque error messages from `notarytool`. Windows code signing involves either an EV certificate (real money, real verification process) or a regular OV certificate (trusts ramp up over time as Microsoft sees signed builds in the wild). Linux signing for `.deb` and `.AppImage` is older, weirder, less consistent.

We do not pretend any of this is simple. We *do* handle every error message the toolchain produces inside `carbon doctor` so that, when the developer runs into it, they get a remediation link rather than the raw output. The tutorial's job here is to walk them through the happy path with a clear sentence about what happens at each step, link them to the doctor output if anything goes wrong, and trust that the doctor + remediation pipeline catches the failures.

The page's conceptual takeaway is **what signing actually does** — it produces a cryptographic statement that "this binary was produced by the holder of certificate X," verifiable by the OS. The developer leaves understanding why their app pops a Gatekeeper dialog when unsigned and a smooth-install experience when signed.

### Page 10: Notarization and the installer

What this page lands: **the final mile**. The developer runs `carbon bundle` (or the equivalent), gets a signed `.dmg` (macOS) or `.msi` (Windows) or `.deb`/`.AppImage` (Linux), and on macOS additionally submits to Apple for notarization and waits for the OK. Notarization takes 5–20 minutes typically, sometimes hours; the tutorial acknowledges this honestly. On Windows, "notarization" is not a separate step — the signing on page 9 was sufficient — but SmartScreen reputation is its own thing, and we mention it.

By the end of this page the developer has a `.dmg` (or equivalent) on their disk that they can email to a friend, who can double-click and install with no scary dialogs. That is the deliverable. That is what "notarized signed installer" means and that is what the tutorial promises.

The page closes with a "what next" section: pointers into the Plugin Author Guide if they want to write a plugin, pointers into the Concepts section if they want to deepen their understanding, pointers into the Compared To pages if they want to evaluate their decision. The tutorial does not end with a sales pitch. It ends with directions.

## The pedagogical principles

The principles I keep returning to as the tutorial gets written:

**One concept per page.** Each page has a single load-bearing idea. If a page covers two ideas, it's two pages.

**The code grows but never balloons.** The final app is around 250 lines of TS/JSX. At no point is the developer staring at a 100-line file they have to refactor. Files appear, grow, sometimes split, but never pile up.

**No dead-end side-quests.** The tutorial does not have "and you can also do this!" sidebars that lead the developer somewhere they then have to back out of. Side notes exist as footnotes or links, not as mid-tutorial detours.

**Real, but bounded.** The clipboard app is real enough to install and use. It is not a stepping stone to a bigger app the tutorial gestures at. By the end, it's done.

**Honest about what's hard.** Code signing is hard. Notarization is slow. The plugin system has fewer plugins than Tauri's. We say all of this in the relevant pages, calmly, with the framing "here's what to do about it."

**Tested, ruthlessly.** Every code sample runs in CI. The full tutorial runs end-to-end in a sandboxed environment as a release-gate test. If a page's sample stops working, the release does not ship.

## How the tutorial gets tested

The CI test harness for the tutorial is, honestly, the highest-leverage piece of infrastructure in this whole epic. Without it, the tutorial rots. With it, the tutorial stays correct in the face of years of framework evolution.

The harness has three layers:

**Per-sample smoke tests.** Each code block in each MDX file is extracted, dropped into a fresh project, and either compiled (TS samples) or run (executable samples) or validated (TOML samples). This catches the most common rot — a renamed function, a changed config field, a removed flag.

**Per-page integration tests.** Each tutorial page describes a specific state ("by the end of this page, the project should...") and a corresponding integration test produces that state from the previous page's state and verifies it. So the page 4 test takes the page 3 final state, applies the page 4 instructions, and verifies the result. This catches rot that single-sample tests miss — instructions that are individually correct but don't compose.

**End-to-end tutorial run.** Once per release, in CI, the full tutorial runs cold in a fresh container: `carbon create`, page-by-page state evolution, `carbon build`, `carbon signer sign` (with test certificates), `carbon bundle`. The result is a signed test artifact that we don't ship but verify. This catches rot that cross-page tests miss — install errors, environment errors, "this works in isolation but breaks when run end-to-end" errors.

The harness is real engineering work — about 3–4 weeks to build properly. It also requires us to keep the tutorial's prose and code in machine-extractable shape, which constrains MDX a little (samples must be in fenced code blocks with explicit metadata, not free-form). Worth the constraint.

## The OS-branching question

Pages 8 through 10 branch by OS. This is unavoidable — the signing and notarization stories are genuinely different on each platform, and pretending otherwise produces a tutorial that's wrong for two of three readers.

The mechanism for branching: the developer picks their OS at the top of page 8 (we can also auto-detect from the browser's user agent, but the manual override exists), and pages 8/9/10 render the relevant variant. The variants share their conceptual prose ("signing is a cryptographic statement…") and diverge on the specific commands, screenshots, and error messages. Astro's content variants handle this cleanly.

We do *not* show a developer the macOS flow if they're on Windows. This is the kind of thing that sounds OK in design ("they can skim it") and is actively harmful in practice (developers do skim, mix up the flows, and end up with an unsigned `.exe` they're trying to upload to Apple). One OS, one path, no temptation to wander.

The fourth-OS question — Linux — is also handled honestly. Linux signing is less standardized; we cover `.deb` signing and `.AppImage` signing as the two main flavors, acknowledge that other distros may need other approaches, and link to community resources. We don't pretend to give a complete Linux distribution guide because there isn't a complete one to give.

## What this brief commits to for v1.0

A 10-page tutorial that ends with a notarized signed installer for whichever OS the developer is on. The clipboard history viewer as the sample app. CI tests that gate every release on tutorial correctness. Three external developers run it cold and produce a working signed installer in under two hours. The tutorial integrates with the rest of the docs site (Concepts, CLI Reference, Threat Model) via cross-references but reads as a standalone narrative.

What's deferred: a video-tutorial version (probably never; videos rot worse than text), a "build your own app from scratch" advanced tutorial after this one (v1.1), translations into other languages (v2+), an AI-assisted "ask the tutorial" feature (probably not, see `14-ai-and-tooling/`).

## Open sub-questions

1. **Is the sample app right?** The clipboard history viewer is my pick but if you have a different one in mind — a Pomodoro timer, a small markdown editor, a regex tester — say so before we start writing. The choice locks in for years; switching mid-stream is expensive.
2. **Is 10 pages the right length?** Vue's tutorial is 15 short steps; Astro's is 7 longer chapters. 10 is in the middle and feels right for the scope. But a longer tutorial (12–14 pages) could land more concepts and feel less rushed; a shorter one (6–8 pages) could feel tighter but skip things. This is editorial judgment that's hard to get right without prototyping.
3. **Should the tutorial assume Bun is installed?** Depends on the CLI language choice (`01-cli/language-choice.md`). If the CLI is Bun-dependent (Option A or D in that file), the tutorial's page 1 has to walk through Bun install. If the CLI is single-binary (Option B or C), it doesn't. The tutorial's prose is shorter in the second case.
4. **What about the "your friend installs the app" closing payoff?** I've described page 10 as ending with the developer holding a signed installer file. A nice closing gesture would be: AirDrop it to a colleague, or upload to a release URL the docs site provides for tutorial-purpose hosting, and watch them install. The latter requires us to host an upload service; the former requires a colleague. Worth thinking about.
5. **Telemetry on tutorial completion?** Knowing how many people start the tutorial and where they drop off would be enormously useful for iterating. We have a strict no-telemetry policy that makes this hard. A possible compromise: an opt-in "send anonymous tutorial-completion ping" at the end. But it cuts against the principle. Probably no for v1.0; revisit if the dropout-debugging need becomes acute.

These can wait. The shape above is the v1.0 commitment.
