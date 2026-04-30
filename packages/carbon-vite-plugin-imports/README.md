# carbon-vite-plugin-imports

Vite plugin that resolves `import 'carbon:*'` virtual modules and validates
imports against the project's `carbon.toml [plugins]` grant list. Build-time
only — zero runtime cost.

## What it does

Lets user code import plugin-exposed APIs through clean ES module syntax
instead of poking at runtime globals:

```ts
// instead of: const ctx = new AudioContext();   // (magic global)
import { AudioContext, OscillatorNode } from "carbon:audio";
const ctx = new AudioContext();
```

At build time, the plugin emits a synthesized virtual module:

```js
// virtual contents of `carbon:audio`
export const AudioContext   = globalThis.AudioContext;
export const OscillatorNode = globalThis.OscillatorNode;
```

The matching native plugin (`carbon-audio` etc.) is responsible for installing
those globals at runtime. The plugin just bridges the import system to that
install.

## Capability validation

`carbon.toml [plugins]` is the user's authoritative grant list. If user code
imports a `carbon:*` module that isn't backed by a granted plugin, the build
fails:

```
[carbon] 'carbon:audio' imported from src/App.tsx but 'audio' is not declared
in carbon.toml [plugins]. Add `audio = true` to [plugins] or remove the import.
```

## Usage

```ts
// vite.config.ts
import { defineConfig } from "vite";
import { carbonImports } from "carbon-vite-plugin-imports";

export default defineConfig({
  plugins: [carbonImports()],
});
```

## Options

| Option                | Type                          | Default                      |
| --------------------- | ----------------------------- | ---------------------------- |
| `debug`               | `boolean`                     | `false`                      |
| `carbonToml`          | `string`                      | `<root>/carbon.toml`         |
| `workspaceRoot`       | `string`                      | walk upward looking for `packages/` |
| `skipCapabilityCheck` | `boolean`                     | `false`                      |
| `extraModules`        | `Record<string, string[]>`    | `{}`                         |

## Recognized modules

| Specifier         | Backed by         | Notes                                      |
| ----------------- | ----------------- | ------------------------------------------ |
| `carbon:audio`    | `carbon-audio`    | Web Audio API classes                      |
| `carbon:image`    | `carbon-image`    | image loading / decoding                   |
| `carbon:canvas`   | `carbon-canvas`   | placeholder for upcoming GPU plugin        |
| `carbon:fs`       | `carbon-fs`       | file IO                                    |
| `carbon:notify`   | `carbon-notify`   | system notifications                       |
| `carbon:tray`     | `carbon-tray`     | system tray                                |

When a plugin ships a `packages/<plugin>/carbon-plugin.toml` manifest, the
manifest's `[exports]` section overrides the hardcoded BUILTIN_MODULES table.
