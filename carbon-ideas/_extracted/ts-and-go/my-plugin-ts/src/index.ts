// =============================================================================
// index.ts — plugin entry.
//
// What happens here:
//
//   1. Re-export the @plugin-decorated `Plugin` class from `plugin.ts`.
//   2. Side-effect import each extension module so its decorator runs and
//      submits the extension to the global registry. The order doesn't
//      matter — decorators are idempotent.
//
// Adding an extension is two steps: create the folder, add an import line
// here. Removing one is removing the line.
// =============================================================================

// Re-exports
export { Plugin } from './plugin.js';
export { PLUGIN_ID, PLUGIN_VERSION } from './plugin-info.generated.js';

// ─── side-effect imports for each extension this plugin fills ────────────────
import './extensions/commands/commands.js';
import './extensions/events/events.js';
import './extensions/widgets/widgets.js';
import './extensions/themes/themes.js';
import './extensions/menus/menus.js';
import './extensions/protocols/protocols.js';
import './extensions/lifecycle/lifecycle.js';
