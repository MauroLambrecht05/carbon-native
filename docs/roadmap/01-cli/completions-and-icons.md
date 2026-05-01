# `carbon completions` and `carbon icon`

Two small but mandatory polish utilities. Each is its own command, takes about a week to ship, and is the kind of thing developers don't notice when it works but actively complain about when it's missing.

## `carbon completions`

`carbon completions <shell>` prints shell completions for the carbon CLI. The output is meant to be captured into the user's shell config:

```bash
# Bash
carbon completions bash > ~/.local/share/bash-completion/completions/carbon

# Zsh
carbon completions zsh > "${fpath[1]}/_carbon"

# Fish
carbon completions fish > ~/.config/fish/completions/carbon.fish

# PowerShell
carbon completions powershell | Out-String | Invoke-Expression
```

Why this matters: every other modern CLI ships completions (cargo, gh, kubectl, terraform, deno). A CLI without completions feels old. The user expects tab-completion of subcommands and flags.

What needs to be completed:

- All top-level verbs (`create`, `dev`, `build`, etc.).
- All subverbs of `signer` and `plugin`.
- All flags (`--target`, `--release`, `--inspect`, etc.) with their value spaces where applicable.
- Plugin names (when in a project) for `carbon plugin remove` and `carbon plugin info`.
- File paths where flags take paths.

The implementation depends on the CLI language choice:

- **Rust CLI**: `clap` ships completion generators for all four shells. One line of code per shell. Trivial.
- **TS-on-Bun CLI**: needs a hand-written generator OR a third-party library (commander has one, yargs has one). More work, still feasible.
- **Hybrid**: completions live in the Rust front-end since that's the layer that handles arg parsing.

Effort: 2–3 days regardless of language.

When does this ship? v1.0 if we're on Rust or hybrid (free with clap). v1.1 if we're on TS-on-Bun (needs a hand-written generator that's a small extra effort).

What about install hooks? Most package managers (homebrew, scoop, snap) have conventions for installing completions automatically. We follow each manager's convention; the user typing the install command above is the manual fallback for non-managed installs.

## `carbon icon`

`carbon icon <input>` generates the multi-format icon set required for OS installers. From a single high-resolution source (typically a 1024×1024 PNG), it produces:

- **Windows**: `.ico` containing 16/32/48/64/128/256 px sizes.
- **macOS**: `.icns` containing the standard set (16/32/64/128/256/512/1024 with @1x and @2x).
- **Linux**: a `hicolor`-style directory tree with separate PNGs at 16/24/32/48/64/96/128/256.
- **App bundle generic**: the source PNG itself, plus a 512×512 for splash screens.

Without this command, a developer has to use ImageMagick or the platform-specific tools (`iconutil` on macOS, etc.) to generate the icon set by hand. That's a footgun: corner pixels, transparency, and the "16x16 needs different anti-aliasing than 256x256" gotcha all conspire to produce icons that look bad. A first-class `carbon icon` command means the developer hands us a 1024 PNG and we handle the rest.

The implementation:

- **In Rust**: `image` crate for resizing, `ico`/`icns` crates for the format-specific encoding. ~200 lines.
- **In Zig**: similar shape, slightly more work because the ecosystem is smaller; might wrap libpng + custom ICO/ICNS writers.
- **In TS-on-Bun**: existing npm packages handle this (`png-to-ico`, `iconutil` shells). Works but is more brittle.

Effort: 3–5 days regardless of language (the resize-quality work is the bulk of it).

What about input formats? PNG is required (alpha channel matters); SVG would be nice (scale-independent source) but adds a Cairo / resvg dependency. Default to PNG-only for v1.0; SVG support in v1.1.

What about the splash-screen case? Splash screens are not part of the icon set in the strict sense (they're full-window images shown at startup), but `carbon icon` is the natural place to have an `--include-splash` flag that generates the splash variants too. Defer: ship icon-only in v1.0, add splash later if it becomes a real demand.

## Why these two are in one file

Two reasons. First, both are small in scope (one week each at most). Bundling them in one file keeps the epic from looking like a sea of tiny entries. Second, both are "plumbing utilities" — neither is a load-bearing feature, but each is non-negotiable for a v1.0 CLI. They share the same shape: tiny investment, visible quality bump.

If you wanted to split: `completions` is its own file in v1.1 (when we ship LSP / VSCode integration in `10-devtools-and-testing/`, the completions story might grow). `icon` stays small forever.

## Open sub-questions

1. **Where does the completions install command go?** Probably `carbon completions install <shell>` does the auto-install for Bash/Zsh/Fish (auto-detects the right path), with `carbon completions <shell>` printing to stdout for manual handling. The auto-install version is v1.1.
2. **Does `carbon icon` modify `carbon.toml`?** Probably not; it just produces files in `./icons/` (or `--out`). The user wires up their `carbon.toml` to point at the resulting files.
3. **What about Linux's snap/flatpak icon requirements?** Different paths and metadata. v1.0 ships hicolor; snap/flatpak adapter scripts are user responsibility (or v1.1 work).
4. **Multi-target icons (one icon for stable channel, one for beta)?** Useful for power users. Not v1.0.
