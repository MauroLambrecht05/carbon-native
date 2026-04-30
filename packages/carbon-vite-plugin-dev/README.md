# carbon-vite-plugin-dev

Dev-only code injection for carbon apps. Wires an error-overlay shim, an
HMR helper, and a `__CARBON_DEV` global into the bundle entry — all stripped
from production builds.

## Mode detection

| Vite command       | `CARBON_DEV` env | Behavior   |
| ------------------ | ---------------- | ---------- |
| `vite serve`       | any              | inject     |
| `vite build`       | `1`              | inject     |
| `vite build`       | unset            | no-op      |

## Usage

```ts
import { defineConfig } from "vite";
import { carbonDev } from "carbon-vite-plugin-dev";

export default defineConfig({
  plugins: [carbonDev({ errorOverlay: true })],
});
```

## What it injects

The plugin appends a small prelude (≈ 1 KB) to the entry chunk:

```js
globalThis.__CARBON_DEV = true;
globalThis.__carbonDebug = (...) => console.log("[carbon:dev]", ...);

addEventListener("error", e => globalThis.__carbon_dev_report?.(e.error));
addEventListener("unhandledrejection", e => globalThis.__carbon_dev_report?.(e.reason));

globalThis.__carbon_hmr_register = fn => { /* ... */ };
globalThis.__carbon_hmr_dispatch = evt => { /* ... */ };
```

User code can guard dev-only branches:

```ts
if (__CARBON_DEV) {
  __carbonDebug("expensive assertion", value);
}
```

In production those branches collapse because `__CARBON_DEV` is never set.
For an even tighter strip, use `carbon-vite-plugin-transforms` — its
DEBUG-block elimination removes whole `if (DEBUG) { ... }` blocks at
build time so they don't even reach the runtime.

## Options

| Option         | Type             | Default | Notes                                       |
| -------------- | ---------------- | ------- | ------------------------------------------- |
| `errorOverlay` | `boolean`        | `true`  | Register top-level `error` listeners.       |
| `hmr`          | `boolean`        | `true`  | Provide `__carbon_hmr_register/dispatch`.   |
| `globals`      | `boolean`        | `true`  | Set `__CARBON_DEV` + `__carbonDebug`.       |
| `debug`        | `boolean`        | `false` | Log per-file injections.                    |
| `forceMode`    | `"dev" | "prod"` | auto    | Override the dev/prod auto-detect.          |
