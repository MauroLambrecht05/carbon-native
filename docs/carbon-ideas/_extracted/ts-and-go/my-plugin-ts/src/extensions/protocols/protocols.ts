// =============================================================================
// extensions/protocols/protocols.ts — Protocols extension impl.
//
// Custom URL schemes routed to this plugin. Scheme names must be lowercase,
// kebab-case, prefixed with the plugin id; `nova plugin verify` enforces it.
// =============================================================================
import {
  extension,
  protocol,
  type ProtocolRequest,
  type ProtocolResponse,
} from '@nova/sdk/ext';

import { Plugin } from '../../plugin.js';

@extension(Plugin)
export class Protocols {
  constructor(private readonly plugin: Plugin) {}

  @protocol({ scheme: 'my-plugin-asset' })
  async handleAsset(req: ProtocolRequest): Promise<ProtocolResponse> {
    const path = new URL(req.url).pathname.slice(1);   // strip '/'
    const bytes = await this.plugin.platform.readPackagedAsset(path);
    return { status: 200, body: bytes, contentTypeFromPath: path };
  }
}
