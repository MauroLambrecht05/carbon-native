import { createSignal, createMemo, onMount, onCleanup, Show, For } from "solid-js";
import { invoke } from "./carbon-client";

interface Settings { theme: "dark" | "light"; fontSize: number; fontFamily: string; }
interface SearchHit { name: string; line: number; snippet: string; }

export default function App() {
  const [notes, setNotes] = createSignal<string[]>([]);
  const [active, setActive] = createSignal<string | null>(null);
  const [content, setContent] = createSignal<string>("");
  const [search, setSearch] = createSignal<string>("");
  const [hits, setHits] = createSignal<SearchHit[]>([]);
  const [view, setView] = createSignal<"editor" | "settings">("editor");
  const [settings, setSettings] = createSignal<Settings>({ theme: "dark", fontSize: 14, fontFamily: "ui-monospace, Menlo, Cascadia Code, monospace" });
  const [info, setInfo] = createSignal<{name: string; version: string; dir: string; runtime: string} | null>(null);
  const [shellReloads, setShellReloads] = createSignal(0);
  const [saveState, setSaveState] = createSignal<"idle" | "saving" | "saved">("idle");

  const wordCount = createMemo(() => content().trim().split(/\s+/).filter(Boolean).length);
  const charCount = createMemo(() => content().length);

  let saveTimer: number | undefined;

  async function refreshList() {
    try { setNotes(await invoke<string[]>("listNotes")); } catch (e) { console.error(e); }
  }

  async function selectNote(name: string) {
    setActive(name);
    setView("editor");
    try { setContent(await invoke<string>("readNote", [name])); } catch (e) { console.error(e); }
  }

  async function newNote() {
    const name = prompt("New note name:", `note-${Date.now()}.md`);
    if (!name) return;
    await invoke("writeNote", [name, ""]);
    await refreshList();
    selectNote(name);
  }

  async function deleteActive(name: string, ev: MouseEvent) {
    ev.stopPropagation();
    if (!confirm(`Delete "${name}"?`)) return;
    await invoke("deleteNote", [name]);
    if (active() === name) { setActive(null); setContent(""); }
    await refreshList();
  }

  function onContentInput(ev: InputEvent) {
    const v = (ev.currentTarget as HTMLTextAreaElement).value;
    setContent(v);
    setSaveState("saving");
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(async () => {
      const name = active();
      if (!name) return;
      await invoke("writeNote", [name, v]);
      setSaveState("saved");
      setTimeout(() => setSaveState("idle"), 800);
    }, 350) as unknown as number;
  }

  async function runSearch(q: string) {
    setSearch(q);
    if (!q.trim()) { setHits([]); return; }
    try { setHits(await invoke<SearchHit[]>("searchNotes", [q])); } catch (e) { console.error(e); }
  }

  async function persistSettings(next: Settings) {
    setSettings(next);
    document.documentElement.dataset.theme = next.theme;
    document.documentElement.style.setProperty("--font-size", `${next.fontSize}px`);
    document.documentElement.style.setProperty("--font-family", next.fontFamily);
    try { await invoke("saveSettings", [next]); } catch (e) { console.error(e); }
  }

  onMount(async () => {
    try { setInfo(await invoke("appInfo")); } catch {}
    try {
      const s = await invoke<Settings>("loadSettings");
      setSettings(s);
      document.documentElement.dataset.theme = s.theme;
      document.documentElement.style.setProperty("--font-size", `${s.fontSize}px`);
      document.documentElement.style.setProperty("--font-family", s.fontFamily);
    } catch {}
    await refreshList();
    const handler = () => setShellReloads(n => n + 1);
    window.addEventListener("carbon:shell-reloaded", handler);
    onCleanup(() => window.removeEventListener("carbon:shell-reloaded", handler));
  });

  return (
    <div class="app">
      <header>
        <h1>Carbon Notes</h1>
        <button class="primary" onClick={newNote}>＋ New</button>
        <button onClick={() => setView(v => v === "editor" ? "settings" : "editor")}>{view() === "editor" ? "Settings" : "Editor"}</button>
        <input class="search" placeholder="Search across notes…" value={search()} onInput={(e) => runSearch(e.currentTarget.value)} />
        <span class="grow"></span>
        <span style="color: var(--muted); font-size: 12px;">{info()?.runtime}</span>
      </header>

      <aside class="sidebar">
        <Show when={hits().length > 0}>
          <div class="section">
            <div class="label">Search results ({hits().length})</div>
            <div class="search-results">
              <For each={hits()}>{(h) => (
                <div class="search-hit" onClick={() => selectNote(h.name)}>
                  <div class="head">{h.name} : line {h.line}</div>
                  <div>{h.snippet}</div>
                </div>
              )}</For>
            </div>
          </div>
        </Show>
        <div class="section">
          <div class="label">Notes ({notes().length})</div>
          <For each={notes()}>{(n) => (
            <div class={`note-item ${active() === n ? "active" : ""}`} onClick={() => selectNote(n)}>
              <span class="name">{n}</span>
              <button class="x" title="Delete" onClick={(e) => deleteActive(n, e)}>✕</button>
            </div>
          )}</For>
          <Show when={notes().length === 0}>
            <div style="padding: 8px 16px; color: var(--muted); font-style: italic;">No notes yet. Hit "＋ New".</div>
          </Show>
        </div>
      </aside>

      <main>
        <Show when={view() === "editor"} fallback={
          <div class="settings">
            <h2>Settings</h2>
            <div class="row">
              <label>Theme</label>
              <select value={settings().theme} onChange={(e) => persistSettings({ ...settings(), theme: e.currentTarget.value as "dark" | "light" })}>
                <option value="dark">Dark</option>
                <option value="light">Light</option>
              </select>
            </div>
            <div class="row">
              <label>Font size</label>
              <input type="number" min="10" max="32" value={settings().fontSize} onChange={(e) => persistSettings({ ...settings(), fontSize: Number(e.currentTarget.value) })} />
            </div>
            <div class="row">
              <label>Font family</label>
              <select value={settings().fontFamily} onChange={(e) => persistSettings({ ...settings(), fontFamily: e.currentTarget.value })}>
                <option value="ui-monospace, Menlo, Cascadia Code, monospace">Mono</option>
                <option value="-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif">System</option>
                <option value="Georgia, Cambria, serif">Serif</option>
              </select>
            </div>
            <p style="color: var(--muted); font-size: 12px; margin-top: 24px;">
              Storage: <code>{info()?.dir}</code><br/>
              Shell reloads: {shellReloads()}
            </p>
          </div>
        }>
          <Show when={active()} fallback={<div class="empty">Select or create a note to start editing.</div>}>
            <div class="editor">
              <textarea value={content()} onInput={onContentInput} placeholder="Write here…"></textarea>
            </div>
          </Show>
        </Show>
      </main>

      <footer>
        <span>{active() ?? "—"}</span>
        <span class="spacer"></span>
        <span>{wordCount()} words</span>
        <span>{charCount()} chars</span>
        <span>{saveState() === "saving" ? "saving…" : saveState() === "saved" ? "saved" : ""}</span>
      </footer>
    </div>
  );
}
