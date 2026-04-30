// file-browser — demo for the fs.read + fs.list capability path.
//
// What's exercised here:
//   - Capability-bound host imports __carbon_fs_list / __carbon_fs_read
//   - Solid signals + memos for navigation state
//   - createPersistentSignal so the path survives HMR reloads
//   - Pure-click navigation (no text input — carbon-mini doesn't have it yet)
//
// UI:
//   ┌─────────────────────────────────────────────┐
//   │  [↑ up]  C:/Users/mauro                     │  ← breadcrumb
//   ├─────────────────────────────────────────────┤
//   │  📁 Documents                               │
//   │  📁 Desktop                                 │
//   │  📄 .gitconfig                              │  ← scrollable list
//   │  …                                          │
//   ├─────────────────────────────────────────────┤
//   │  Selected: .gitconfig                       │
//   │  size: 412 B · ext: gitconfig               │  ← detail panel
//   └─────────────────────────────────────────────┘

import { mount, createPersistentSignal, createSignal } from "carbon-mini-runtime";
import { createMemo } from "solid-js";

declare const __carbon_fs_list: (path: string) => string;
declare const __carbon_fs_read: (path: string) => string;

// Root we open at. ${USERPROFILE} expansion happens on the host side, but
// the host imports are fed literal paths — so we hard-code a sensible
// Windows default and let the user navigate anywhere reachable under it.
// Linux/mac: tweak to "/home" or similar; this example targets Windows.
const START_PATH = "C:/Users";

interface Selected {
  name: string;
  isDir: boolean;
  size: number;
  ext: string;
}

function FileBrowser() {
  const [path, setPath] = createPersistentSignal<string>("file-browser.path", START_PATH);
  const [error, setError] = createSignal<string>("");
  const [selected, setSelected] = createSignal<Selected | null>(null);

  // Re-list whenever path() changes. Failures (e.g. permission denied,
  // path doesn't exist) surface as a friendly error instead of crashing.
  const entries = createMemo<string[]>(() => {
    setError("");
    try {
      const raw = __carbon_fs_list(path());
      return raw.split("\n").filter((s) => s.length > 0);
    } catch (e: any) {
      setError(String(e?.message ?? e ?? "unknown error"));
      return [];
    }
  });

  const navigateInto = (name: string) => {
    setSelected(null);
    setPath((p) => (p.endsWith("/") ? p + name : p + "/" + name));
  };

  const navigateUp = () => {
    setSelected(null);
    setPath((p) => {
      const parts = p.split("/").filter(Boolean);
      // Drive-letter root on Windows: "C:" — keep it as "C:/" so listing works.
      if (parts.length <= 1) return parts[0] ? parts[0] + "/" : "/";
      parts.pop();
      return parts.join("/");
    });
  };

  // We can't statvfs-style `stat` an entry without a host import for it.
  // Workaround: try to read the file as text. If it succeeds, we know it's
  // a file and can report its byte length. If it throws, we treat it as
  // a directory candidate. This isn't perfect (binary files explode the
  // string size, fs.read fails on dirs) but it's good enough for a demo
  // of click-only navigation.
  const inspect = (name: string) => {
    const full = path().endsWith("/") ? path() + name : path() + "/" + name;
    const ext = name.includes(".") ? name.slice(name.lastIndexOf(".") + 1) : "";
    try {
      const data = __carbon_fs_read(full);
      setSelected({ name, isDir: false, size: data.length, ext });
    } catch {
      // Read failed — assume directory. Click again to navigate in.
      setSelected({ name, isDir: true, size: 0, ext: "" });
    }
  };

  const handleEntryClick = (name: string) => {
    const sel = selected();
    if (sel && sel.name === name && sel.isDir) {
      // Second click on a directory: enter it.
      navigateInto(name);
      return;
    }
    inspect(name);
  };

  return (
    <view class="p-4 gap-3 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">carbon-mini file browser</text>

      {/* breadcrumb row */}
      <view class="flex gap-2">
        <view
          class="px-3 py-1 bg-gray-200 rounded"
          style={{ width: 64, height: 32 }}
          onClick={navigateUp}
        >
          <text class="text-gray-800">↑ up</text>
        </view>
        <view class="px-3 py-1 bg-gray-100 rounded" style={{ height: 32 }}>
          <text class="text-gray-700">{path()}</text>
        </view>
      </view>

      {/* error surface */}
      {error() !== "" && (
        <view class="px-3 py-2 rounded" style={{ backgroundColor: "#fee2e2" }}>
          <text style={{ color: "#991b1b" }}>error: {error()}</text>
        </view>
      )}

      {/* entry list */}
      <view class="flex flex-col gap-1">
        {entries().map((name) => {
          const isSelected = () => selected()?.name === name;
          // Heuristic icon: dot in name → file, otherwise probably a dir.
          // (We can't ask the host without an extra capability.)
          const icon = name.includes(".") ? "📄" : "📁";
          return (
            <view
              class="px-2 py-1 rounded"
              style={{
                backgroundColor: isSelected() ? "#dbeafe" : "transparent",
              }}
              onClick={() => handleEntryClick(name)}
            >
              <text class="text-gray-800">
                {icon}  {name}
              </text>
            </view>
          );
        })}
      </view>

      {/* detail panel */}
      {selected() !== null && (
        <view class="p-3 mt-2 rounded gap-1 flex flex-col" style={{ backgroundColor: "#f3f4f6" }}>
          <text class="text-base text-gray-900">selected: {selected()!.name}</text>
          {selected()!.isDir ? (
            <text class="text-gray-600">directory · click again to enter</text>
          ) : (
            <text class="text-gray-600">
              size: {selected()!.size} bytes · ext: {selected()!.ext || "(none)"}
            </text>
          )}
        </view>
      )}
    </view>
  );
}

mount(() => <FileBrowser />);
