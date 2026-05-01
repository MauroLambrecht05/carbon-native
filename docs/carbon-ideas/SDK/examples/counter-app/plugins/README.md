# plugins

Native plugins for this app. Each subfolder is one plugin compiled to a
`.dll` (`.so` / `.dylib` on other platforms) and loaded by the Carbon host
at startup.

Create a new plugin from this directory:

```sh
carbon plugin create my-plugin --use-rust
# or
carbon plugin create my-plugin --use-zig
```

The CLI will:

1. Copy the matching template from `SDK/template/<lang>/` into
   `plugins/my-plugin/`.
2. Register the plugin in `carbon.config.ts` under `plugins[]`.
3. Wire the build into `carbon dev` / `carbon build` so the produced
   `.dll` is copied next to the app bundle and surfaced to the TS side
   via `import { invoke } from "@carbon/runtime"`.
