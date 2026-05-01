# babel-preset-char

Babel preset for [Char](../core) — Carbon's native-first UI framework.

This preset:

1. Wraps reactive prop expressions in zero-arg arrow functions so the
   framework's renderer can subscribe one effect per prop / per style key.
2. Configures the JSX transform to import `jsx`, `jsxs`, and `Fragment`
   from `@carbon/char/jsx-runtime`.

## Usage

```jsonc
// babel.config.json
{
  "presets": [
    ["@babel/preset-env", { "targets": { "esmodules": true } }],
    "@babel/preset-typescript",
    "babel-preset-char"
  ],
  "plugins": ["@carbon/dsl-babel"]
}
```

If you use the Carbon DSL, configure it with `runtime: "char"` so its
lowered output targets `@carbon/char` instead of Solid:

```jsonc
{
  "plugins": [["@carbon/dsl-babel", { "runtime": "char" }]]
}
```

## Order

Inside a single Babel run, this preset must:

- run **after** `@babel/preset-typescript` (so the AST contains no TS syntax);
- run **after** `@carbon/dsl-babel` (so DSL constructs are already lowered);
- run **before** `@babel/preset-env` (so we still see JSX, not its lowered form).

The preset's two passes run in the order documented in
[`framework/docs/13-babel-preset.md`](../docs/13-babel-preset.md).

## Options

```ts
{
  importSource?: string;       // default "@carbon/char"
  development?: boolean;       // default false; emits jsxDEV with source info
  reactive?: {
    propsBindings?: string[]; // additional identifier names to treat as reactive props
                              // (default: just "props")
  };
}
```
