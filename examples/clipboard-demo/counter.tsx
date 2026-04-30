// clipboard-demo — carbon-clipboard Web Clipboard API demo.
//
// This example depends on the carbon-clipboard plugin being loaded via the
// [plugins.clipboard] section in carbon.toml. The plugin loader is being
// implemented by a parallel agent (carbon-mini); until that lands, this
// bundle still BUILDS clean — `import { read, write } from "carbon:clipboard"`
// is resolved at build time to two property reads off globalThis. At RUNTIME
// the calls will reject with "carbon-clipboard not loaded: …" until the
// loader actually installs the matching globals.
//
// Once the loader is in:
//   1. carbon-mini parses `[plugins.clipboard]` from carbon.toml.
//   2. dlopens carbon_clipboard.dll, dlsyms carbon_plugin_register, calls it.
//   3. The plugin installs the underscore-prefixed sync helpers via
//      carbon_js_set_global_function and evals the Promise-wrapper bootstrap.
//   4. This component's `onClick` handlers now actually talk to the OS
//      clipboard.

import { mount } from "carbon-mini-runtime";
import { createSignal } from "solid-js";
import { read, write } from "carbon:clipboard";

function ClipboardDemo() {
  const [readValue, setReadValue] = createSignal<string>("(nothing read yet)");
  const [status, setStatus] = createSignal("ready");

  const onRead = async () => {
    setStatus("reading…");
    try {
      const text = await read();
      setReadValue(text);
      setStatus(`read ${text.length} char${text.length === 1 ? "" : "s"}`);
    } catch (e: any) {
      setStatus(`read failed: ${e?.message ?? e}`);
    }
  };

  const onWrite = async () => {
    setStatus("writing…");
    try {
      await write("Hello from carbon!");
      setStatus("wrote 'Hello from carbon!' to clipboard");
    } catch (e: any) {
      setStatus(`write failed: ${e?.message ?? e}`);
    }
  };

  const onWriteTimestamp = async () => {
    setStatus("writing…");
    try {
      const text = `Carbon clipboard demo — ${new Date().toISOString()}`;
      await write(text);
      setStatus(`wrote: ${text}`);
    } catch (e: any) {
      setStatus(`write failed: ${e?.message ?? e}`);
    }
  };

  return (
    <view class="p-6 gap-4 flex flex-col bg-white">
      <text class="text-2xl text-gray-900">carbon-clipboard demo</text>
      <text class="text-sm text-gray-500">{status()}</text>

      {/* Action row */}
      <view class="flex gap-3">
        <view
          class="px-4 py-2 rounded-md"
          style={{ backgroundColor: "#3b82f6", width: 140, height: 40 }}
          onClick={onRead}
        >
          <text class="text-white">Read clipboard</text>
        </view>
        <view
          class="px-4 py-2 rounded-md"
          style={{ backgroundColor: "#10b981", width: 140, height: 40 }}
          onClick={onWrite}
        >
          <text class="text-white">Write 'Hello'</text>
        </view>
        <view
          class="px-4 py-2 rounded-md"
          style={{ backgroundColor: "#8b5cf6", width: 180, height: 40 }}
          onClick={onWriteTimestamp}
        >
          <text class="text-white">Write timestamp</text>
        </view>
      </view>

      {/* Read result */}
      <view class="gap-2 flex flex-col">
        <text class="text-gray-700">Last read value:</text>
        <view class="px-3 py-2 rounded bg-gray-100" style={{ minHeight: 60 }}>
          <text class="text-gray-900 text-sm">{readValue()}</text>
        </view>
      </view>

      <text class="text-xs text-gray-400 mt-2">
        carbon-clipboard plugin · arboard backend · Web Clipboard API shape
      </text>
    </view>
  );
}

mount(() => <ClipboardDemo />);
