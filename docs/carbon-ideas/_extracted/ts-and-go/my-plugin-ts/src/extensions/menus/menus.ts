// =============================================================================
// extensions/menus/menus.ts — Menus extension impl.
//
// Each item references a command exposed by this plugin's Commands extension.
// The engine wires click → command call automatically using the same
// permission table that protects direct invocations.
// =============================================================================
import { extension, menus, type MenuItem } from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';
import { PLUGIN_ID } from '../../plugin-info.generated.js';

@extension(Plugin)
export class Menus {
  @menus()
  contributions(): MenuItem[] {
    return [
      {
        id: 'clipboard.read',
        title: 'Read Clipboard',
        command: `${PLUGIN_ID}.readClipboard`,
        location: { kind: 'app-menu', menu: 'Edit' },
        group: 'clipboard',
        order: 10,
      },
      {
        id: 'clipboard.paste-as',
        title: 'Paste As\u2026',
        command: `${PLUGIN_ID}.writeClipboard`,
        location: { kind: 'context-menu', target: 'editor.text' },
        when: 'editorHasSelection',
      },
    ];
  }
}
