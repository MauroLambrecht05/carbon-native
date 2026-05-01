# dashboard

Showcases the matured Char framework + DSL surface in one app:

| Feature | Where |
|---|---|
| `Suspense` boundary holding async data | `App.tsx`, `ProcessList.tsx` |
| `ErrorBoundary` with reset | `App.tsx` |
| `useBox` (post-layout effect) | `Header.tsx` |
| `For` over a signal of arrays | `ProcessList.tsx` |
| `onFrame` hook (frame scope) | `CpuPanel.tsx` |
| DSL `native signal` | `CpuPanel.tsx` |
| DSL `native fn` | `ProcessList.tsx` |
| DSL `@needs` permission | both panels |
| DSL `draw` block (sparkline) | `CpuPanel.tsx` |
| `suspensify(promise)` | `ProcessList.tsx` |

Assumes a sibling `plugins/sysinfo/` (Rust or Zig) exposing
`cpu_usage` (event) and `list_processes` (command). The system-info-app
in `SDK/examples/` ships a working version of this plugin.
