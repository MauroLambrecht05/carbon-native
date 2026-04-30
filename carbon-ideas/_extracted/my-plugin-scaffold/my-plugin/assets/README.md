# Assets

Static files this plugin contributes to the host binary at build time. The
roots referenced from `[package.metadata.nova.assets]` in `Cargo.toml`:

| Root          | Layout                                            | Used by                  |
| ------------- | ------------------------------------------------- | ------------------------ |
| `themes/`     | `<theme-name>.json`                               | the `Themes` extension   |
| `icons/`      | `<icon-name>.svg` (preferred) or `.png`           | the `Menus` extension    |

Reference assets from extension code with paths relative to the root:

```rust
#[nova::theme(name = "Solarized Dark", path = "solarized-dark.json")]
//                                          ^^^^^^^^^^^^^^^^^^^^^^^
//                                          relative to assets/themes/
```

Anything not under one of these roots is invisible to the engine — files
sitting loose at the top of `assets/` won't be packaged.

`nova plugin verify` checks that every `path` referenced from a `#[nova::*]`
attribute resolves to a real file under the appropriate root.
