// =============================================================================
// tests/integration.test.ts — vitest against @nova/testing's headless harness.
//
// Importing the plugin's entry runs all decorator side-effects, so the plugin
// is registered with the engine before TestApp.build() is awaited.
// =============================================================================
import { describe, expect, it } from 'vitest';
import { TestApp } from '@nova/testing';

import { PLUGIN_ID } from '../src/plugin-info.generated.js';
import '../src/index.js';   // side-effect: registers the plugin

describe('my-plugin', () => {
  it('ping round-trips', async () => {
    const app = await TestApp.builder().build();
    const echoed = await app.invoke<string>(`${PLUGIN_ID}.ping`, { message: 'hi' });
    expect(echoed).toBe('hi');
  });

  it('read without permission is denied', async () => {
    const app = await TestApp.builder().build();
    await expect(
      app.invoke<string>(`${PLUGIN_ID}.readClipboard`),
    ).rejects.toMatchObject({ kind: 'permission-denied' });
  });

  it('extension inventory finds every implemented point', async () => {
    const app = await TestApp.builder().build();
    const mounted = app.mountedExtensionPoints(PLUGIN_ID).sort();
    expect(mounted).toEqual([
      'commands', 'events', 'lifecycle', 'menus',
      'protocols', 'themes', 'widgets',
    ]);
  });
});
