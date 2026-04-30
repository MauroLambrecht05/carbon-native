// =============================================================================
// extensions/themes/themes.ts — Themes extension impl.
//
// Each @theme references a JSON file under assets/themes/. The engine merges
// every plugin's themes into a single registry at host-build time.
// =============================================================================
import { extension, theme } from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';

@extension(Plugin)
export class Themes {
  @theme({ name: 'Solarized Dark', path: 'solarized-dark.json' })
  declare solarizedDark: void;

  @theme({ name: 'Solarized Light', path: 'solarized-light.json' })
  declare solarizedLight: void;
}
