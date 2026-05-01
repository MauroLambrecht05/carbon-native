# counter-app

Minimal example for the Carbon SDK. Single counter rendered through the host
engine (Skia, no DOM) with Solid.js as the reactive layer and Babel handling
JSX/TS transforms.

## Run

```sh
pnpm install
pnpm dev
```

## Layout

```
counter-app/
├─ carbon.config.ts     # app + window config consumed by the host
├─ babel.config.json    # Solid universal preset → Carbon runtime
├─ tsconfig.json
├─ package.json
├─ assets/              # icons, fonts (loaded by the engine, not bundled)
└─ src/
   ├─ main.ts           # entry — mounts <App/> into the host root
   ├─ App.tsx
   ├─ components/
   │  ├─ Counter.tsx
   │  └─ Header.tsx
   ├─ stores/
   │  └─ counterStore.ts
   └─ styles/
      └─ theme.ts
```

The engine is global (installed once on the host). Projects only ship their
TypeScript/Solid code; the `carbon` CLI compiles it via Babel and hands the
resulting bundle to the native runtime.

## Where to look next

This example is intentionally TS-only — no plugins, no permissions, no
draw blocks — so you can see the runtime in isolation. For an example
that exercises the full SDK surface (a native plugin, handles, events,
permission negotiation, a draw block), open
[`../system-info-app/`](../system-info-app/).
