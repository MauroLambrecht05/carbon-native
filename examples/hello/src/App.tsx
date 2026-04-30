// One file. UI + shell. Decorators mark which side runs where.
//
// In v0.1 we run shell code in rquickjs without auto-extraction;
// see src/shell.ts for the @shell-side functions, hand-extracted.
// v0.2 task: SWC plugin auto-extracts from THIS file.

import { createSignal, onMount, Show } from "solid-js";
import { invoke } from "./carbon-client";

export default function App() {
  const [count, setCount] = createSignal(0);
  const [savedAt, setSavedAt] = createSignal<string | null>(null);
  const [shellReloads, setShellReloads] = createSignal(0);

  onMount(async () => {
    try {
      const c = await invoke<number>("loadCount", []);
      setCount(c);
    } catch (e) {
      console.warn("loadCount failed (shell may be loading):", e);
    }
    // Listen for shell hot-reloads
    window.addEventListener("carbon:shell-reloaded", () => {
      setShellReloads((n) => n + 1);
    });
  });

  const save = async () => {
    try {
      const path = await invoke<string>("saveCount", [count()]);
      setSavedAt(path);
    } catch (e) {
      console.error("save failed:", e);
    }
  };

  return (
    <div class="app">
      <h1>Carbon Hello</h1>
      <p class="sub">Solid + system webview + rquickjs shell — single binary, single codebase.</p>
      <div class="card">
        <h2>Count: {count()}</h2>
        <div class="row">
          <button class="primary" onClick={() => setCount(c => c + 1)}>Increment</button>
          <button onClick={() => setCount(0)}>Reset</button>
          <button onClick={save}>Save to disk</button>
        </div>
        <Show when={savedAt()}>
          <p class="info">Saved to <code>{savedAt()}</code></p>
        </Show>
      </div>
      <div class="card">
        <h3>Hot reload telemetry</h3>
        <p>Shell hot-reloads observed: <strong>{shellReloads()}</strong></p>
        <p class="hint">Edit <code>src/shell.ts</code> and save — this counter increments without losing UI state.</p>
      </div>
    </div>
  );
}
