# Templates strategy

`carbon create my-app` is the first command a developer runs. Before they have read a line of documentation, before they have a mental model of the framework, before they know what a signal is — they have run that command and they are looking at a directory full of files. Those files are the framework's first impression in the medium of code. If they are too sparse the developer is lost; if they are too dense the developer is overwhelmed; if they are subtly wrong, the developer copy-pastes the subtle wrongness into every project they ever build.

This brief covers the *strategic shape* of templates — what carbon-native scaffolds, what each template teaches by example, what we deliberately leave out, and how templates relate to the tutorial and the framework's evolution. The CLI mechanics of how templates are downloaded, parameterized, and instantiated live in `01-cli/command-surface.md`. The component-level decisions about what stdlib pieces a template imports live in `11-stdlib/templates.md`. This file owns the editorial question: **what does the developer find when they open the template, and why?**

## The three v1 templates

There are three templates in v1.0. Not one, not five. Three is the number I keep coming back to and the number every successful framework has converged on for its initial release.

One template is too few because no single template can serve both the "I want to try the absolute minimum to feel the framework" reader and the "I want a real-shaped starting point for my project" reader. They are different audiences with different goals; one template that tries to serve both ends up serving neither.

Five templates is too many because templates rot. Each one is a small project that has to build, run, exercise the framework's current APIs, and not embarrass us when a developer opens it. Maintaining five templates costs about 2.5x what maintaining three costs (the failure modes correlate, so you don't pay 5x); the marginal value of templates four and five is small. Tauri ships about a dozen templates and roughly half of them are stale at any given time. We are not going to do that.

The three are: **`minimal`**, **`with-plugin`**, **`devtool-app`**. Each lands a specific reader and teaches by example. The CLI mechanics of how they're picked are in `01-cli/command-surface.md`'s discussion of `carbon create`'s interactive prompts.

## `minimal`: the smallest thing that runs

The `minimal` template is for the reader who wants to type `carbon create my-app` and immediately have something on screen. They don't yet care about plugins, capabilities, signing, or distribution. They want to see the framework do its basic thing: open a window, render JSX, react to a click.

The contents:

- A `package.json` with one dependency (`@carbon/runtime`) and three scripts (`dev`, `build`, `bundle`).
- A `carbon.toml` with the bare minimum: app name, version, kernel version, no plugins.
- A `src/main.tsx` with a `<Window>` containing a `<Text>` and a `<Button>`. The button increments a counter signal.
- A `tsconfig.json` configured for the carbon-native flavor of JSX.
- A `.gitignore` covering `node_modules/`, `dist/`, `.carbon-cache/`.
- A `README.md` of about 20 lines: what to run, where to look next.

That is the entire template. Maybe 80 lines of code total across all files, including config. The smallest functional carbon-native app, with zero ceremony.

The template's pedagogical job is **to be readable in 90 seconds**. A developer should be able to open the project, glance at the four or five files, and have a mental model of "I see, the runtime exports JSX intrinsics, I render them, signals make things reactive, that's the whole framework." If any file in `minimal` requires more than 30 seconds to understand, it doesn't belong there.

What the template *deliberately does not include*: any plugin, any capability declaration (because there are no plugins to declare against), any styling beyond the default theme, any persistence, any test setup, any CI configuration. All of these are real and important; none of them belong in `minimal`. Each addition is something a developer reading the template would have to wonder about, and the goal is zero wondering.

The `minimal` template is also the only template where we are willing to sacrifice a little real-world fidelity for clarity. A real project would have ESLint configured, would have a stricter `tsconfig`, would have a multi-file structure even at this size. `minimal` does not, because the cost (a developer trying to map `minimal` to their real project habits) is small and the gain (the developer reads the template in 90 seconds) is large. The other two templates are real-shaped; `minimal` is deliberately minimal.

## `with-plugin`: the framework's actual surface

The `with-plugin` template is for the reader who has run through `minimal` and wants to know "OK, but how does this thing actually integrate with the OS?" It's also the template the tutorial uses as its starting point — pages 1–4 of the tutorial assume this template, then pages 5–10 modify it.

The contents add, on top of `minimal`:

- One plugin declared in `carbon.toml`: `@carbon/plugin-clipboard`. Picked because it's small, instantly relatable, and uses the same capability shape as every other plugin.
- A `[capabilities]` section in `carbon.toml` declaring `clipboard.read` and `clipboard.write`.
- A `carbon.lock` file (committed, per the capability codegen in `04-security-and-capabilities/`) showing the resolved capability set.
- A `src/main.tsx` that demonstrates importing the clipboard binding, calling `read()` and `write()`, and wiring those calls to UI buttons. The app: a small "clipboard echo" — read what's on the clipboard, show it on screen, let the user write something back.
- A short `README.md` (about 40 lines) that explicitly walks through the plugin pattern: declare in TOML, import binding, call function, capability is enforced at the host boundary.

Total code: about 150 lines. Still small but no longer trivially small. The template is real enough that you can read every file and understand what the framework's value proposition is. The OS-integration story, the security-via-capabilities story, and the "this is what real plugin code looks like" story are all visible in 150 lines.

The pedagogical job of `with-plugin` is **to demonstrate the framework's real shape**. Every concept that distinguishes carbon-native from a "JSX renders to canvas" toy framework is present: plugins, capabilities, the lockfile, the binding-import pattern. After reading `with-plugin`, a developer can plausibly extrapolate to "and if I added a different plugin, it would look the same, just with a different capability and a different binding." That extrapolation is the framework's value proposition in a nutshell.

What `with-plugin` does *not* include: persistence (file system plugin not declared), system tray, notifications, any UI beyond the basic JSX components. Those are introduced in the tutorial as the developer progresses through pages 5–10. The template is the *starting* point; the tutorial does the additive work.

There's a deliberate choice here that's worth surfacing: the `with-plugin` template uses the clipboard plugin specifically. Not the file system plugin (which would teach more but introduces async I/O and path-scoping immediately). Not the HTTP plugin (which has its own complications around proxies, retries, and host-scoping). The clipboard plugin's API is approximately `read()` and `write()` — synchronous-feeling, error-handling-trivial, instantly relatable. This is the right surface to introduce the plugin pattern on. Other plugins get harder fast.

## `devtool-app`: what carbon-native is for

The `devtool-app` template is for the reader who has decided "I am going to build something real with this." They want a starting point that resembles the shape of an actual carbon-native app, with the kinds of structural decisions a real project has to make pre-made and the small ceremonies that distinguish a "I'm playing" project from a "I'm building" project already in place.

This template is the answer to a specific question: **what does carbon-native think a real app looks like?** That's not a neutral question. The answer carries opinion: this is the structure we recommend, this is the test pattern we endorse, this is the way state should flow, this is how plugins should be organized. A developer who picks `devtool-app` and just builds on top of it will end up with a project that the framework team would also have built. That alignment is the value.

The contents add, on top of `with-plugin`:

- A multi-file source structure: `src/main.tsx` as the entry point, `src/components/` for components, `src/state/` for signal-based stores, `src/plugins/` for plugin facades that wrap the raw bindings in app-friendly APIs.
- Three plugins instead of one: `@carbon/plugin-clipboard`, `@carbon/plugin-fs` (path-scoped to a project-specific data directory), `@carbon/plugin-tray` (for a system tray icon — gracefully degrades on Linux distros that don't have a tray).
- A `tests/` directory with one example unit test (using whichever testing harness `10-devtools-and-testing/` settles on) and one example integration test that exercises a plugin call.
- An `app-icon/` directory with the source SVG plus pre-generated PNGs at the conventional sizes; this is what `carbon icon` is going to produce, but the template provides one so the developer doesn't have to think about icons until they care.
- A `README.md` that's longer (about 80 lines) and that explicitly walks through the structural decisions: why state lives in `src/state/`, why plugins are wrapped in `src/plugins/` facades, why the testing setup is what it is.
- A pre-configured `prettier.config` and `eslint.config` (or whichever linter ecosystem we end up settling on for v1).

Total code: maybe 600–800 lines. Real-project-shaped, structurally opinionated, but still bounded enough that a developer can read all of it in a session.

The pedagogical job of `devtool-app` is **to be the project shape carbon-native recommends**. It is the template that, six months after a developer has been using carbon-native, they will look back at and say "yes, my project still mostly looks like this; the conventions held up." That is the bar.

The app the template implements: a small **scratchpad** — a single-window app where the user can paste text snippets, label them, search them, and pin some to a system-tray menu for quick re-paste. It exercises clipboard (the same plugin the tutorial uses), filesystem persistence (so snippets survive restarts), and the system tray (for the quick-paste affordance). It's a real, useful thing — many developers maintain a tool like this — and it's the right size to demonstrate "here's what the structural conventions look like in a real project."

I keep going back and forth on whether `devtool-app` should be a scratchpad, a clipboard-history viewer (mirroring the tutorial), or something else. The argument for "different from the tutorial": a developer who completes the tutorial and then opens `devtool-app` should see something they haven't already built; otherwise the template feels redundant. The argument for "same as the tutorial": consistency reinforces the patterns and lets us use the tutorial's example app as the template's content. I lean toward "different but similar" — the scratchpad and the clipboard-history viewer are cousins, share most plugins, and feel like they came from the same family.

## What's not in v1

A fourth template — **`dashboard`** — was in the source material from `production/v2/11-ecosystem-maturity.md`. The pitch: a multi-window app demonstrating per-window state, inter-window choreography, and the kind of structural choices a more complex carbon-native app would need. Useful but not v1 because (a) multi-window is itself not the v1 default, and (b) it would be the largest of the templates by some margin, raising the maintenance cost.

A fifth template — **`code-editor`** or **`terminal`** — was also in the v2 source material as part of the broader ecosystem expansion. These are interesting but they assume specific stdlib components that are themselves v2 deliverables (the CodeEditor and Terminal components in `11-stdlib/`). Templates can't get ahead of the components they rely on.

A **`marketing-site`** template was floated in some discussions, the idea being a landing-page-shaped app that's deployed as both a desktop binary and a web target. This bumps into `13-web-migration/` decisions and is dependent on web target work that is itself uncommitted. Not v1.

The principle: **templates demonstrate what the framework can do today**. If a template implies a feature that's still v2, the template is also v2. Templates don't speculate.

## Templates and the tutorial

The tutorial uses `with-plugin` as its starting point. This is a deliberate alignment. Pages 1–4 of the tutorial assume the developer has run `carbon create my-app` and selected `with-plugin`; pages 5–10 modify the template's code through additive instructions.

The alignment matters because it means the tutorial's prose can refer to "the file the template gave you" without ambiguity. It also means that maintaining the tutorial and maintaining the `with-plugin` template are coupled — when the framework's APIs change, the tutorial's first few pages and the template both need to update, and they need to update consistently.

The mechanism for keeping them consistent: the tutorial's CI test harness (described in `tutorial-strategy.md`) starts from a fresh `carbon create my-app --template with-plugin` and applies the tutorial's per-page instructions in sequence. If the template changes in a way that breaks the tutorial's first page, the tutorial's CI fails. If the tutorial's instructions change in a way that no longer reaches the template's expected next state, the tutorial's CI fails. They evolve together by force.

The `minimal` and `devtool-app` templates are not used by the tutorial, so they're free to evolve more independently. But they're still tested — `carbon dev` and `carbon build` run on them in CI on every release.

## Templates and stdlib coupling

Each template imports a small set of stdlib components — `<Window>`, `<Pane>`, `<Text>`, `<Button>`, `<TextInput>` are typical. The exact set depends on the stdlib decisions in `11-stdlib/`. The principle for which stdlib components a template uses: **only the smallest set that makes the template's code natural to read**.

A template should not import `<DataTable>` to show three rows of clipboard history. It should not use `<Theme>` machinery for an app that doesn't need theming. It should not pull in animation primitives for a button that doesn't animate. The temptation is real — bigger imports make the framework look more featureful — but the cost is that the developer reading the template wonders about every imported symbol.

The `devtool-app` template is the exception, because it's *meant* to demonstrate the framework's recommended structure, including a richer set of components. But even there, the rule is "use components the app meaningfully needs," not "use components to flex the framework's surface."

## Versioning, freshness, and the rot problem

Templates rot. This is the single hardest sustained engineering problem in this brief. A template that builds clean today fails to build in six months because a dependency had a breaking change, or a plugin's API shifted, or a `tsconfig` field name changed. Tauri's templates have had this problem; create-react-app had it for years (was eventually deprecated in favor of Vite); Next.js's templates require constant maintenance.

The defenses:

**CI runs `carbon create` for every template against the latest framework on every release.** This catches the most common rot — a breaking framework change that wasn't propagated to the templates. The CI runs `carbon create my-app --template <name>`, then `carbon dev` for a few seconds (to verify the app starts), then `carbon build`, then `carbon bundle` (with test certificates for signing). Failure on any of these blocks the release.

**Templates are versioned with the framework.** `carbon create my-app --template with-plugin@1.2` produces the v1.2-era template; the default produces the latest. This lets a developer pick a template that matches the framework version they're running, which matters during transitions when the latest template might not yet have shipped.

**Templates live in the same monorepo.** Not in a separate repository the way some projects do it. Same monorepo means a PR that breaks a template fails CI in the same PR that broke it; out-of-repo templates have a delayed feedback loop and rot faster.

**A "template tax" on framework changes.** Any breaking change to the framework's public API includes a template-update commit in the same PR. We treat this the way the Rust ecosystem treats edition migrations — it's part of the cost of the change, not a follow-up.

This is real engineering discipline. Without it, the templates rot within months of v1.0 launch and the developer's first impression becomes "the templates don't even build, what kind of framework is this?" That failure mode kills adoption.

## Custom templates and the URL question

Tauri lets a developer pass `--template <github-url>` to `carbon create`, and the CLI fetches the template from the given URL. This is good for community templates — a developer can publish a starter project and others can use it without us curating.

This is a v1.0 inclusion if we can make it secure (the template fetch involves running arbitrary `package.json` scripts; the first install of a malicious template is a remote code execution waiting to happen). The mitigations: fetch the template, parse its `carbon.toml` to extract the capability declarations, show the developer the capabilities the template will install with, get explicit consent before proceeding. This is the same pattern the plugin install flow uses. Same shape, parallel implementation.

If we can't get the security right by v1.0, custom URL templates ship in v1.1. Either way, by v1.x there is a path for community-published templates that doesn't require us to curate.

A separate idea — a *registry* of community templates that we curate — is v2 territory. v1 ships only the three first-party templates plus optional URL-based templates; v2 may add a curated registry if there's demand.

## What this brief commits to for v1.0

Three templates: `minimal`, `with-plugin`, `devtool-app`. Each is build-tested in CI. Each is documented in the docs site (each gets a "Templates" page describing what's in it and what to read next). The `with-plugin` template is the tutorial's starting point and is co-evolved with the tutorial. Templates are versioned with the framework. URL-based custom templates ship in v1.0 if security can be settled, v1.1 otherwise.

What's deferred: `dashboard` (v1.x or v2 depending on multi-window), `code-editor` and `terminal` (v2, dependent on stdlib components), curated community-template registry (v2).

## Open sub-questions

1. **Is the sample-app shape for `devtool-app` correct as a scratchpad?** Or should it be something else — a regex tester, a JSON formatter, a small launcher? The choice influences the template's perceived seriousness; "scratchpad" implies developer-tool which fits the framework's audience well, but other developer-tool shapes are also valid.
2. **Does the tutorial *require* `with-plugin`, or can it work from `minimal`?** Coupling the tutorial to `with-plugin` means a developer who happens to run `carbon create --template minimal` and then opens the tutorial finds a mismatch. Two solutions: (a) the tutorial's first page explicitly says "use `with-plugin`," (b) the tutorial works from either template with one branching paragraph. Probably (a) but think about it.
3. **Should `devtool-app` ship with CI configuration files (`.github/workflows/build.yml`)?** Pre-configured CI is a nice gesture but assumes GitHub specifically. Tauri does this; many users like it; some users (GitLab, self-hosted) find it irrelevant. Probably yes for v1.0 polish, with a clear "rename or remove if you're not on GitHub" comment.
4. **Do templates use `pnpm`, `npm`, or `bun`?** Depends on the CLI language choice (`01-cli/language-choice.md`). If Bun is the assumed runtime, templates use Bun's lockfile shape (`bun.lockb`); if not, probably `pnpm` (since it's the modern default and Bun-compatible). Affects the template's `package.json` and lock file shape.
5. **Is `minimal` truly necessary, or can `with-plugin` serve both audiences?** The argument for cutting `minimal`: maintenance cost is non-trivial and the developer who wants the smallest thing can manually delete the plugin from `with-plugin`. The argument for keeping it: the cognitive cost of "delete this stuff to get the simple version" is real and deters the audience that wanted simple. I lean toward keeping `minimal`; the maintenance cost is small (it's a tiny project) and the audience matters.

These can wait. The shape above is the v1.0 commitment.
