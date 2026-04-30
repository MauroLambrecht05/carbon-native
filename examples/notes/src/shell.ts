// Carbon Notes — shell-side host code. 8 commands.
//
// Capability-checked host imports declared globally by carbon-runtime:
declare const __carbon_fs_write: (path: string, data: string) => void;
declare const __carbon_fs_read: (path: string) => string;
declare const __carbon_fs_list: (dir: string) => string;
declare const __carbon_fs_remove: (path: string) => void;
declare const __carbon_fs_mkdir: (dir: string) => void;
declare const __carbon_app_data_dir: () => string;

const HOME = (() => {
  // The app data dir lives at $LOCALAPPDATA\notes-0.1.0; the notes dir lives at $USERPROFILE\.notes-bench
  // We'll use a fixed path under USERPROFILE for cross-stack parity with Tauri.
  return "${USERPROFILE}/.notes-bench";
})();

function notesDir(): string {
  return HOME;
}

function notePath(name: string): string {
  // Strip path separators to keep notes flat in the dir.
  const safe = name.replace(/[\\/]/g, "_");
  return `${notesDir()}/${safe}`;
}

function ensureDir() {
  try { __carbon_fs_mkdir(notesDir()); } catch {}
}

function listNotes(): string[] {
  ensureDir();
  try {
    const out = __carbon_fs_list(notesDir());
    if (!out) return [];
    return out.split("\n").filter(n => n && !n.startsWith(".") && n !== "settings.json");
  } catch {
    return [];
  }
}

function readNote(name: string): string {
  try { return __carbon_fs_read(notePath(name)); } catch { return ""; }
}

function writeNote(name: string, content: string): string {
  ensureDir();
  __carbon_fs_write(notePath(name), content);
  return name;
}

function deleteNote(name: string): boolean {
  try { __carbon_fs_remove(notePath(name)); return true; } catch { return false; }
}

interface SearchHit { name: string; line: number; snippet: string; }

function searchNotes(query: string): SearchHit[] {
  if (!query) return [];
  const q = query.toLowerCase();
  const hits: SearchHit[] = [];
  for (const name of listNotes()) {
    const text = readNote(name);
    const lines = text.split("\n");
    for (let i = 0; i < lines.length; i++) {
      if (lines[i].toLowerCase().includes(q)) {
        hits.push({
          name,
          line: i + 1,
          snippet: lines[i].length > 120 ? lines[i].slice(0, 120) + "…" : lines[i],
        });
        if (hits.length >= 50) return hits;
      }
    }
  }
  return hits;
}

function appInfo() {
  return {
    name: "Carbon Notes",
    version: "0.1.0",
    dir: notesDir(),
    runtime: "carbon-native v0.1 (rquickjs)",
  };
}

interface Settings { theme: "dark" | "light"; fontSize: number; fontFamily: string; }
const SETTINGS_PATH = `${HOME}/settings.json`;

function loadSettings(): Settings {
  try {
    const raw = __carbon_fs_read(SETTINGS_PATH);
    return JSON.parse(raw);
  } catch {
    return { theme: "dark", fontSize: 14, fontFamily: "ui-monospace, Menlo, Cascadia Code, monospace" };
  }
}

function saveSettings(settings: Settings): void {
  ensureDir();
  __carbon_fs_write(SETTINGS_PATH, JSON.stringify(settings, null, 2));
}

(globalThis as any).__carbon_dispatch = (fnName: string, argsJson: string) => {
  const args = JSON.parse(argsJson);
  const handlers: Record<string, (...args: any[]) => any> = {
    listNotes,
    readNote,
    writeNote,
    deleteNote,
    searchNotes,
    appInfo,
    loadSettings,
    saveSettings,
  };
  const h = handlers[fnName];
  if (!h) throw new Error(`unknown shell fn: ${fnName}`);
  return h(...args);
};

console.log("[shell] carbon notes shell loaded — 8 commands ready");

