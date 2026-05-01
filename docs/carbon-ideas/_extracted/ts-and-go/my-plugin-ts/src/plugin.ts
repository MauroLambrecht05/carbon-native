// =============================================================================
// plugin.ts — Plugin class (state container).
//
// `@plugin` registers the class as the owner of any `@extension(Plugin)`
// declarations elsewhere in the package. The id is read from the generated
// `plugin-info.generated.ts` so it agrees with package.json#name and the
// folder name.
// =============================================================================
import { plugin, type SetupContext } from '@nova/sdk/ext';

import { PlatformHandle } from './platform/platform.js';
import { PLUGIN_ID } from './plugin-info.generated.js';

@plugin({ id: PLUGIN_ID })
export class Plugin {
  /** Platform-specific resource handles. See src/platform/. */
  readonly platform: PlatformHandle;

  /** Last clipboard value observed; used to debounce `clipboard:changed`. */
  #lastClipboard: string | undefined;
  readonly #lock = new AsyncLock();

  private constructor(platform: PlatformHandle) {
    this.platform = platform;
  }

  /**
   * Engine-invoked constructor. Runs once on the engine runtime, after
   * the runtime is up but before any extension method is called.
   */
  static async create(ctx: SetupContext): Promise<Plugin> {
    const platform = await PlatformHandle.initialize(ctx);
    return new Plugin(platform);
  }

  /**
   * Atomically replaces the last-seen clipboard value, returning `true` if
   * it changed. Used by command handlers to debounce events.
   */
  async updateLastClipboard(next: string): Promise<boolean> {
    return this.#lock.run(() => {
      if (this.#lastClipboard === next) return false;
      this.#lastClipboard = next;
      return true;
    });
  }
}

// Tiny mutex helper kept private to this file.
class AsyncLock {
  #tail: Promise<unknown> = Promise.resolve();
  run<T>(fn: () => T | Promise<T>): Promise<T> {
    const next = this.#tail.then(fn);
    this.#tail = next.catch(() => {});
    return next;
  }
}
