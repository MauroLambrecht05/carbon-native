# Templates

This is a feature brief for the templates that `carbon create` scaffolds at v1.0. Three templates ship: `minimal`, `with-plugin`, and `devtool-app`. Each is a real working project. Each demonstrates a specific shape of carbon-native app. Each is what an evaluator looking at carbon-native for the first time will form their first impression from.

The templates question is at the boundary between this epic and two others: `01-cli/command-surface.md` (which owns the `carbon create` verb itself) and `15-documentation-and-onboarding/templates-strategy.md` (which owns the broader "what is the developer's first hour like" question). This file owns the *contents* of the templates — what they include, what they demonstrate, what they leave out — because templates are a stdlib question: they ship the v1 component set, the v1 first-party plugin set, and they show how those compose.

## Why templates matter beyond the obvious

A starter template does three jobs in one. First, it's the developer's first hour with the framework. If `carbon create my-app && carbon dev` doesn't produce a running window in 60 seconds, we lost them in the first hour, and we get one shot at the first impression. Second, it's a working specification of the framework's recommended patterns. The structure of the template is implicit guidance: "this is how we lay out a project, this is where state goes, this is how plugins are declared." Third, it's a reference implementation we maintain for the v1 lifecycle. Every change to the framework, the stdlib, the plugin ABI, the build pipeline — the templates have to keep working through all of it. That maintenance cost is real and should constrain the count.

Three templates is the right number for v1.0. Four is one too many if we don't have a clear use case for the fourth. Two leaves a gap (a one-template scaffold tells you nothing about how plugins integrate). Three lets us cover three useful shapes: bare-minimum, plugin-using, and "what most people building on carbon-native today are building."

## The three v1 templates

### `minimal` — the zero-plugin starter

The smallest possible carbon-native app that runs, renders something, and reacts to user input. Single window, no plugins, no `@carbon/stdlib` imports. Just: kernel + JSX + Solid + tiny-skia.

What's in the project tree:

```
my-app/
├── carbon.toml          # app manifest, no plugins
├── src/
│   ├── main.tsx         # entry point
│   └── app.tsx          # the app's root component
├── public/
│   └── icon.png         # one icon, fed to `carbon icon` for multi-format generation
├── tsconfig.json
├── package.json
└── README.md            # generated, with the next steps and link to docs
```

The `app.tsx` is roughly thirty lines. A signal, a button that increments it, a paragraph that displays it. The classic counter, but rendered through tiny-skia, not the DOM. It demonstrates: JSX entrypoint, signal-based reactivity, event handling, basic layout. It does not demonstrate stdlib usage (deliberately — `minimal` is the no-stdlib path so the developer can see what the kernel surface looks like raw).

Why this template exists: some developers want to know what they're getting into before committing to the stdlib's opinions. They want the smallest comprehensible thing. The template should be readable end-to-end in five minutes and inspire confidence that "this isn't a magic black box." Vite's `vite create` minimal template is the model — small, complete, no surprises.

What it does not include: no router (single component does it all), no plugin (proves that an app can ship without any), no theming (one theme, hardcoded values — the only place in the templates where hardcoded values are OK because we're explicitly outside stdlib here), no state management (signals only), no test scaffolding (deliberate; `15-documentation-and-onboarding/` owns the question of whether the templates ship tests).

The `minimal` template is also what `carbon create my-app` defaults to if the developer skips the interactive prompts (e.g., `carbon create my-app --yes`). It's the path of least surprise.

### `with-plugin` — the first-party-plugin demonstration

The same shape as `minimal`, but with one plugin installed and used. The point is to demonstrate: how a plugin is declared in `carbon.toml`, how the capability declaration works, how the JSX bindings get imported, how the native call flows through the runtime.

The plugin we use is `@carbon/plugin-clipboard`. It's the smallest, most self-contained first-party plugin (per `first-party-plugins.md`), the capability surface is intuitive (`os.clipboard.read`, `os.clipboard.write`), and the demonstration is concrete: the app has a "copy to clipboard" button and a "paste from clipboard" button. Click copy, paste it somewhere else and verify, type something elsewhere and copy it, click paste in the app, see it appear.

What's in the project tree:

```
my-app/
├── carbon.toml          # app manifest with [plugins."@carbon/plugin-clipboard"]
├── src/
│   ├── main.tsx
│   ├── app.tsx          # uses @carbon/plugin-clipboard via @needs annotations
│   └── ClipboardDemo.tsx
├── public/
│   └── icon.png
├── tsconfig.json
├── package.json
└── README.md
```

The `app.tsx` is roughly fifty lines. It imports the clipboard plugin's TS bindings, declares `@needs("os.clipboard.read")` and `@needs("os.clipboard.write")` annotations on the relevant functions, and shows the lockfile that `carbon dev` generates listing those capabilities.

The README explicitly walks the developer through:

1. Where the plugin is declared (`carbon.toml`).
2. Where the capability annotations live (the source code with `@needs`).
3. Where the lockfile lives (`carbon-capabilities.lock`).
4. How a code review would see a capability change (the lockfile diff).
5. How to add another plugin (`carbon plugin add @carbon/plugin-fs`).

This is the template that demonstrates the *carbon-native value proposition* most directly. The capability codegen, which is Bet 4 (`00-the-frame/the-five-load-bearing-bets.md§Bet 4`), only matters if developers see it work. The `with-plugin` template is where they see it.

Why clipboard and not, say, `fs` or `http`? Because clipboard is the cheapest plugin — fast to install, fast to demo, doesn't require the user to provide a server or a file path. The demo is "click button, see it work." `fs` would require us to pick a directory to read; `http` would require an example endpoint that might rate-limit or go down. Clipboard is the most demonstration-friendly capability.

### `devtool-app` — the realistic small-app template

The "what most people building on carbon-native today are building" template. A small developer utility — the kind of thing carbon-native is genuinely good at — with the v1 stdlib in use, multiple plugins, real navigation, real layout, real state. This template is the developer's first encounter with what a *real* carbon-native app looks like.

The specific app: a JSON formatter and validator. Paste JSON in one panel, see it formatted in another, see validation errors inline, copy-format-clear buttons, recent-history sidebar. Optional: load from file, save to file.

Why this app shape:

- **It's a real app developers will recognise.** Every developer has used or thought about building one. It's relatable.
- **It exercises the v1 stdlib genuinely.** Layout (`<Stack>`, `<Split>` for the two panels, `<Sidebar>` for history), Form (`<Textarea>`, `<Button>`), Navigation (probably not multi-route, but maybe a settings panel via `<Tabs>`), Theming (light/dark), VirtualFor (the history list, virtualised because we want to demonstrate it).
- **It uses several plugins.** `@carbon/plugin-clipboard` for copy, `@carbon/plugin-fs` for save/load, `@carbon/plugin-dialog` for the file picker. Three plugins, each declared, each capability-scoped.
- **It's not trivial but it's not huge.** A motivated developer can read the entire codebase in twenty minutes. The whole project is maybe 800 lines of TypeScript across 8–10 files.

What's in the project tree:

```
my-app/
├── carbon.toml          # 3 plugins declared
├── src/
│   ├── main.tsx
│   ├── App.tsx
│   ├── theme.ts         # token definitions
│   ├── components/
│   │   ├── EditorPane.tsx
│   │   ├── PreviewPane.tsx
│   │   ├── HistorySidebar.tsx
│   │   ├── Toolbar.tsx
│   │   └── Settings.tsx
│   ├── state/
│   │   └── history.ts   # signal-based store
│   └── lib/
│       └── parse.ts     # JSON parsing, error annotations
├── public/
│   └── icon.png
├── carbon-capabilities.lock # checked in, demonstrates the diff-on-PR workflow
├── tsconfig.json
├── package.json
└── README.md
```

The README walks through:

1. The project shape and what each directory is for.
2. How state is managed (a small store, not Redux, not "any of these works").
3. How plugins compose (clipboard for copy, fs for save, dialog to pick where).
4. How the capability lockfile works in practice.
5. How to extend it (add a YAML formatter as a second route — gentle "now you try it" exercise).

This is the template that gives the developer their first taste of the carbon-native developer experience as a whole. If `devtool-app` is enjoyable to read and modify, the framework wins them. If it's confusing or feels heavy, we lose them.

## What about a `dashboard` template?

`production/v2/11-ecosystem-maturity.md§11.4` lists `dashboard` as a v2 template, and it's also flagged in `01-cli/command-surface.md` as worth shipping but not v1. Specifically it's a multi-window app demonstrating per-window state and inter-window communication.

Why `dashboard` defers:

- **Multi-window is not the v1 default.** Per `00-the-frame/`, v1 ships single-window-first. Multi-window is a v1.1 commitment for the framework layer (`08-framework-layer/`) and the routing layer (`v1-component-set.md` Navigation section). Until the multi-window story is settled, a `dashboard` template would either ship with a half-baked multi-window pattern (locking us into something we'd want to change) or with a workaround that doesn't demonstrate what the template's name promises.
- **It's the wrong shape for "first 10 minutes."** A dashboard with three windows and inter-window state is too much to absorb on first contact. Developers who need that level of complexity can read the docs once they're past the basics.
- **It overlaps with `devtool-app`.** Both are "real-shape app demonstrating stdlib + plugins." Two such templates is redundant; pick the smaller, more universally-relatable one.

`dashboard` ships when multi-window does — probably v1.1 stdlib alongside the multi-window router commitment in `v1-component-set.md`.

## What about templates from URLs?

Tauri's CLI supports `--template <git-url>` for arbitrary community templates. `01-cli/command-surface.md` flags this as plausible for v1.0 inclusion under "what's not in the v1.0 set that I want to flag." From the templates side, this is mostly fine — we host the three first-party templates; community templates are git-cloned and run.

The risk: a malicious template can run arbitrary code via `package.json` install scripts or `carbon dev` startup. The mitigation: `carbon create --template <url>` should require a confirmation prompt that explicitly says "this template will run code from <author>; continue?" The same way `npm init` works.

This is in scope for `01-cli/command-surface.md` to decide; this file just notes that from the templates side, supporting URL-based templates is cheap. If we ship it, the community templates registry referenced in `production/v2/11-ecosystem-maturity.md§11.4` is the natural directory.

## What's specifically in each `README.md`

Every template ships a `README.md` that's not generic boilerplate. Each one tells the developer:

- **What this template demonstrates.** One paragraph, plain language. "This is a working JSON formatter built on carbon-native. It demonstrates layout primitives, three first-party plugins, and the capability lockfile."
- **The next three commands.** `carbon dev` (run it), `carbon build` (build it), `carbon bundle` (package it). Three commands, three lines, no ceremony.
- **Where to learn more.** Link to the docs site. Link to the relevant chapter for whatever the template demonstrates.
- **A couple of "now you try" exercises.** Specific, scoped, achievable. "Add a third button that clears the clipboard." "Add a YAML formatter as a second tab." This converts a template from "thing you read" into "thing you modified," which is the conversion that turns curious developers into committed ones.

Generic READMEs are a smell. Every template's README is hand-written.

## Effort estimate

The templates themselves are small projects. The expensive part is keeping them current.

- **Building the three templates initially**: about 1 week of work each (more for `devtool-app` because it's 800 lines, less for `minimal` because it's 30 lines). Total maybe 2 weeks.
- **CI to test every template**: per `production/v2/11-ecosystem-maturity.md§11.4`, CI runs `carbon create` for every template against the latest engine on every release. Setting this up: 3–5 days. Maintaining it: ongoing, ~1 hour per release.
- **Maintenance over the v1.x lifecycle**: every framework change that affects templates requires updating them and re-running CI. Probably 2–4 hours per minor release on average; spikes during plugin ABI changes.

Total: 2–3 weeks initial, then per-release maintenance.

## How `carbon create` actually invokes templates

The mechanics live in `01-cli/command-surface.md` and the dev-loop file in that epic. Briefly: `carbon create my-app` prompts the developer (interactive by default; `--yes` skips), takes their template choice (or `--template <name>` non-interactive), copies the template directory, runs interpolation on `{{name}}` placeholders in `carbon.toml` and `package.json`, runs `pnpm install` (or the developer's package manager), and prints the next-steps.

The first-time experience target from `01-cli/`: from `carbon create` to first window in under 60 seconds. The templates have to be small enough and the install has to be fast enough to hit this.

## What we explicitly do not ship

- **A `react` or `vue` template.** Carbon-native is built on Solid (per `00-the-frame/what-we-are.md`). Templates that pretend otherwise mislead developers. If a future framework-layer decision adds React/Vue compatibility, templates follow then.
- **A "production-ready SaaS" template** with auth, billing, server backend. That's a different shape of project; carbon-native is desktop, not cloud-first. The templates stay desktop-shape.
- **A web-export template** until/unless `13-web-migration/` resolves. The web target is open-question.
- **A mobile template** until/unless `12-mobile-migration/` resolves. Same reason.

These absences are deliberate. Templates pretending to be things we don't fully support are worse than not having them.

## Open sub-questions

1. **Do templates ship tests by default?** A `tests/` directory with one example test, run via `carbon test` (which doesn't exist in v1, only `vitest` integration). The argument for: tests are good practice, set the expectation. The argument against: it's noise in the template that the developer didn't ask for, and `carbon test` isn't a v1.0 verb. Probably no tests in v1 templates; revisit at v1.2.
2. **Do templates ship CI configuration (`.github/workflows/`)?** Same argument shape. Probably no CI config in v1 templates; the docs site has a "set up CI" page that's a copy-paste away. Revisit if user feedback says otherwise.
3. **Do templates use TypeScript or allow JavaScript?** TypeScript only. Carbon-native's capability codegen and DSL annotations require type information; JavaScript is a dead end. We don't pretend otherwise.
4. **Is the `devtool-app` template the JSON formatter, or something else (regex tester, color picker, clipboard history)?** The choice barely matters — any of these works. JSON formatter is the most universally relatable; it can be revised based on what the team finds easiest to maintain.
5. **What templates ship at v1.1?** `dashboard` (multi-window, when multi-window lands), `motion` (animations + gestures, when `motion/` package lands), maybe `editor` (the v2 stdlib CodeEditor demo, when v2). The cadence is "templates ship as the features they demonstrate ship," not in advance.
6. **Are templates hosted in the main repo or a separate `carbon-templates` repo?** Tauri does separate repos per template; that's good for git-clone-from-url installs, less good for keeping them in sync with framework changes. Probably main repo for v1.0, with a possible split later if they grow.
