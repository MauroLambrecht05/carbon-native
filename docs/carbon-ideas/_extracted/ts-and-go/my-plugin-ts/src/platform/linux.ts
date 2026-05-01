// =============================================================================
// platform/linux.ts — linux backend.
// =============================================================================
import { NovaError, type SetupContext } from '@nova/sdk/ext';

export class Backend {
  static async initialize(_ctx: SetupContext): Promise<Backend> {
    return new Backend();
  }

  async readClipboard(): Promise<string> {
    throw NovaError.notAvailable('linux clipboard not yet implemented');
  }

  async writeClipboard(_text: string): Promise<void> {
    throw NovaError.notAvailable('linux clipboard not yet implemented');
  }

  async readPackagedAsset(_path: string): Promise<Uint8Array> {
    throw NovaError.notAvailable('packaged assets not yet implemented');
  }
}
