// =============================================================================
// extensions/commands/commands.ts — Commands extension impl.
//
// Each `@command`-decorated method is exposed to consumers as
// `nova.plugins.<id>.<methodName>`. The decorator:
//
//   1. Registers the method with the dispatcher under the plugin's namespace.
//   2. Wires the permission check against the host's capability config.
//   3. Records the type info (TS reflection via decorator metadata) so
//      `nova plugin scan` mirrors it into the generated TS surface for
//      *other* plugins. This plugin's own .d.ts already covers it.
//
// Constructor injection: the engine passes the owning Plugin instance to
// every @extension class. Don't `new` extension classes yourself.
// =============================================================================
import { command, extension, type Window } from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';
import * as clipboard from './clipboard.js';

@extension(Plugin)
export class Commands {
  constructor(private readonly plugin: Plugin) {}

  // ── readClipboard ───────────────────────────────────────────────────────
  @command({ permission: 'allow-read-clipboard' })
  async readClipboard(): Promise<string> {
    return clipboard.read(this.plugin);
  }

  // ── writeClipboard ──────────────────────────────────────────────────────
  @command({ permission: 'allow-write-clipboard' })
  async writeClipboard(text: string, window: Window): Promise<void> {
    await clipboard.write(this.plugin, text, window);
  }

  // ── ping ────────────────────────────────────────────────────────────────
  // Sync, no permission. Smoke test for the plumbing.
  @command()
  ping(message: string): string {
    return message;
  }
}
