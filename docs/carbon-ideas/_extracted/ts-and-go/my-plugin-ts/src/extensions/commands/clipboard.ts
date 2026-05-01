// =============================================================================
// extensions/commands/clipboard.ts — handler bodies.
//
// Group commands by topic (one file per cluster) once you have more than a
// handful. The decorated class in commands.ts stays a thin dispatch table.
// =============================================================================
import { NovaError, type Window } from '@nova/sdk/ext';

import type { Plugin } from '../../plugin.js';
import * as platformClipboard from '../../platform/platform.js';
import type { ClipboardChanged } from '../events/payloads.js';

const MAX_CLIPBOARD_BYTES = 8 * 1024 * 1024;

export async function read(plugin: Plugin): Promise<string> {
  return platformClipboard.clipboard.read(plugin.platform);
}

export async function write(plugin: Plugin, text: string, window: Window): Promise<void> {
  // TextEncoder is the right size measure here — strings are UTF-16 in JS but
  // serialize to UTF-8 on the wire.
  const byteLength = new TextEncoder().encode(text).byteLength;
  if (byteLength > MAX_CLIPBOARD_BYTES) {
    throw NovaError.invalidArgument(`text exceeds ${MAX_CLIPBOARD_BYTES} bytes`);
  }

  await platformClipboard.clipboard.write(plugin.platform, text);

  if (await plugin.updateLastClipboard(text)) {
    const payload: ClipboardChanged = {
      contents: text,
      timestampMs: Date.now(),
    };
    await window.emit('clipboard:changed', payload);
  }
}
