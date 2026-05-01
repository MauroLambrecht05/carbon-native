// =============================================================================
// platform/platform.ts — cross-cutting OS abstraction.
//
// Per-OS files (linux.ts / macos.ts / windows.ts) provide a `Backend` class
// conforming to the same shape; this file picks one at module load via a
// process.platform switch and re-exports the subsystem facades.
// =============================================================================
import { NovaError, type SetupContext } from '@nova/sdk/ext';

import type { Backend as BackendType } from './linux.js';

let Backend: typeof BackendType;
switch (process.platform) {
  case 'linux':
    ({ Backend } = await import('./linux.js'));
    break;
  case 'darwin':
    ({ Backend } = await import('./macos.js'));
    break;
  case 'win32':
    ({ Backend } = await import('./windows.js'));
    break;
  default:
    throw NovaError.notAvailable(`unsupported platform: ${process.platform}`);
}

export class PlatformHandle {
  private constructor(readonly backend: BackendType) {}

  static async initialize(ctx: SetupContext): Promise<PlatformHandle> {
    return new PlatformHandle(await Backend.initialize(ctx));
  }

  readPackagedAsset(path: string): Promise<Uint8Array> {
    return this.backend.readPackagedAsset(path);
  }
}

export const clipboard = {
  read(handle: PlatformHandle | { platform: PlatformHandle }): Promise<string> {
    const h = 'platform' in handle ? handle.platform : handle;
    return h.backend.readClipboard();
  },
  write(
    handle: PlatformHandle | { platform: PlatformHandle },
    text: string,
  ): Promise<void> {
    const h = 'platform' in handle ? handle.platform : handle;
    return h.backend.writeClipboard(text);
  },
};
