// =============================================================================
// extensions/events/events.ts — Events extension impl.
//
// Declarative. Actual emission happens from inside command handlers via
// `Window.emit`. Declaring an event here gives the engine the payload type,
// the event name, and a codegen anchor for hosts that want
// `onClipboardChanged(handler)` typed helpers in their TS.
// =============================================================================
import { event, extension } from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';
import type { ClipboardChanged } from './payloads.js';

@extension(Plugin)
export class Events {
  // One @event per declared channel. The decorator records (name,
  // payload-type) into the event registry. The method body never runs.
  @event<ClipboardChanged>('clipboard:changed')
  declare clipboardChanged: void;
}
