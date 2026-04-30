// =============================================================================
// extensions/lifecycle/lifecycle.ts — Lifecycle extension impl.
//
// Hooks into the engine lifecycle. Implement only the methods you need;
// every method has a do-nothing default. Lifecycle is the only place
// engine-internal events flow into the plugin without going through @command.
// =============================================================================
import {
  extension,
  lifecycle,
  log,
  type SetupContext,
  type ShutdownReason,
  type WindowEvent,
} from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';
import { PLUGIN_ID } from '../../plugin-info.generated.js';

@extension(Plugin)
export class Lifecycle {
  @lifecycle('on-load')
  async onLoad(_ctx: SetupContext): Promise<void> {
    log.info(`plugin ${PLUGIN_ID} loaded`);
  }

  @lifecycle('on-window-event')
  onWindowEvent(event: WindowEvent): void {
    // Hot path — filter aggressively.
    switch (event.kind) {
      case 'focus-gained':
        log.trace('focus gained — clipboard re-poll scheduled');
        break;
      case 'close-requested':
        log.debug('close requested');
        break;
    }
  }

  @lifecycle('on-shutdown')
  async onShutdown(reason: ShutdownReason): Promise<void> {
    log.info(`plugin ${PLUGIN_ID} shutting down: ${reason}`);
  }
}
