# carbon init — Project Presets

`carbon init` supports multiple **preset stacks** that define what dependencies and configuration get bundled with your project.

## Quick Start

```bash
# Minimal blank stack (default)
carbon init my-app

# With Tailwind CSS
carbon init my-app --preset tailwind

# With three.js + GPU canvas
carbon init my-app --preset three
```

## Presets

### `blank` (default)

**Minimal runtime setup — no styling framework, no demo code.**

- **Dependencies:**
  - `carbon-mini-runtime` (required)
  - `solid-js` (required)
  - Build tools (typescript, Vite plugins)

- **Configuration:**
  - QuickJS bytecode compilation enabled
  - No styling framework

- **Use when:** You want to build from scratch with minimal overhead, or integrate your own design system.

```bash
carbon init my-app --preset blank
# or just: carbon init my-app
```

---

### `tailwind`

**Blank + Tailwind CSS configured for utility-first styling.**

- **Additional Dependencies:**
  - `tailwindcss` (devDependency)
  - Vite plugin for Tailwind class discovery

- **Configuration:**
  - `[tailwind] enabled = true` in carbon.toml
  - Tailwind classes work immediately on `<view>` and `<text>` elements

- **Use when:** You want rapid UI development with utility classes, or prefer Tailwind's approach.

```bash
carbon init my-app --preset tailwind
# or: carbon init my-app -p tailwind
```

---

### `three`

**Blank + three.js and GPU canvas for 3D graphics.**

- **Additional Dependencies:**
  - `three` (for 3D math and geometry)
  - `carbon-three-renderer` (three.js → Carbon bridge)
  - GPU canvas configured in runtime

- **Configuration:**
  - `[runtime.plugins.canvas]` with GPU capability grant
  - Bytecode compilation enabled
  - Ready for <canvas> elements in your JSX

- **Use when:** You're building 3D visualizations, AR experiences, or data visualization.

```bash
carbon init my-app --preset three
# or: carbon init my-app -p 3d
```

---

## Preset Details

### What Each Preset Includes

| Feature | blank | tailwind | three |
|---------|-------|----------|-------|
| Solid.js | ✓ | ✓ | ✓ |
| TypeScript | ✓ | ✓ | ✓ |
| HMR support | ✓ | ✓ | ✓ |
| Tailwind CSS | ✗ | ✓ | ✗ |
| three.js | ✗ | ✗ | ✓ |
| GPU canvas | ✗ | ✗ | ✓ |
| Bytecode compile | ✓ | ✓ | ✓ |

### Project Structure

All presets create the same directory structure:

```
my-app/
├── App.tsx              ← Your entry point (can be deleted/renamed)
├── carbon.toml          ← Runtime config (preset-specific)
├── package.json         ← Dependencies (preset-specific)
├── tsconfig.json        ← TypeScript config
├── .gitignore          ← Git ignore rules
└── node_modules/       ← (after bun install)
```

---

## Adding Presets to Your Project

You can mix presets by adding dependencies to `package.json` and configuration to `carbon.toml` after scaffolding:

```bash
# Start with blank
carbon init my-app

# Add tailwind
cd my-app
# Add to devDependencies in package.json:
#   "tailwindcss": "^3.4.0"
# Add to carbon.toml:
#   [tailwind]
#   enabled = true
bun install
```

Or start with `tailwind` and add `three` later.

---

## Flags

- `--preset <name>` or `-p <name>` — Choose a preset (blank/tailwind/three)
- `--here` — Scaffold in current directory instead of creating subdirectory
- `--no-install` — Skip `bun install` (you'll run it manually)
- `--run` — Automatically start `carbon dev` after scaffolding
- `--backend <name>` — Use a different runtime (webview2, verso, etc.)

---

## Examples

```bash
# Blank with automatic dev startup
carbon init my-app --run

# Tailwind without installing dependencies
carbon init my-app --preset tailwind --no-install

# Three.js in current directory
carbon init . --preset three --here

# Verso backend with Tailwind
carbon init my-app --preset tailwind --backend verso
```

---

## Performance

- **Scaffolding time:** <5ms (all templates embedded at compile time)
- **Installation time:** ~30-60s (`bun install` downloads dependencies)
- **HMR startup:** <100ms regardless of preset

---

## Adding New Presets

To add a new preset (e.g., `--preset astro`):

1. Create `cli/rust/src/templates/preset-astro.toml.tmpl` with carbon.toml config
2. Create `cli/rust/src/templates/preset-astro-package.json.tmpl` with dependencies
3. Add to `Preset` enum in `cli/rust/src/commands/init.rs`
4. Include templates via `include_str!`
5. Add match arm in template selection logic

Rebuild the CLI and the new preset is available.

---

## Troubleshooting

**"No such file or directory" on `bun install`:**
- Make sure Bun is installed: `bun --version`
- Or skip install with `--no-install` and run `bun install` manually

**Tailwind classes not working:**
- Make sure `carbon.toml` has `[tailwind] enabled = true`
- Verify class names are used on `<view>` elements (not plain `<div>`)
- Run `bun install` to ensure tailwindcss is installed

**three.js imports failing:**
- Make sure `--preset three` was used (includes `carbon-three-renderer`)
- Check `package.json` includes both `three` and `carbon-three-renderer`
- GPU canvas requires Phase 2+ runtime (check carbon.toml backend version)
