// =============================================================================
// extensions/widgets/widgets.ts — Widgets extension impl.
// =============================================================================
import { extension, widget } from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';
import { GaugeWidget } from './gauge.js';

@extension(Plugin)
export class Widgets {
  // One @widget per contributed widget. The decorator registers the tag
  // under this plugin's namespace (<my-plugin:gauge ... />), hooks the
  // implementation into the renderer, and emits a JSX type augmentation
  // into the host's generated TS surface.
  @widget({ tag: 'gauge', impl: GaugeWidget })
  declare gauge: void;
}
