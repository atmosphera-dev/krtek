import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { runMullvadAction } from '../../../src/renderer/features/home/utils';

describe('Turning Mullvad on and off', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  const settle = async (result: Promise<boolean>) => {
    await vi.runAllTimersAsync();
    return result;
  };

  it('should say nothing about a failure that did not last', async () => {
    const run = vi
      .fn<() => Promise<void>>()
      .mockRejectedValueOnce(new Error('on purpose'))
      .mockResolvedValue();
    expect(await settle(runMullvadAction(run, () => true))).toBe(true);
    expect(run).toHaveBeenCalledTimes(2);
  });

  it('should report that it never worked', async () => {
    const run = vi.fn(() => Promise.reject(new Error('on purpose')));
    expect(await settle(runMullvadAction(run, () => true))).toBe(false);
    // At once, and after pauses of 0.5, 1, 2, 2, 2 and 2 seconds.
    expect(run).toHaveBeenCalledTimes(7);
  });

  it('should report a service that never answers', async () => {
    const run = vi.fn(() => new Promise<void>(() => {}));
    expect(await settle(runMullvadAction(run, () => true))).toBe(false);
    expect(run).toHaveBeenCalledTimes(1);
  });

  // Otherwise "connect" could come after the "disconnect" that the user clicked later.
  it('should stop without a problem once the user wants something else', async () => {
    let isWanted = true;
    const run = vi.fn(() => {
      isWanted = false;
      return Promise.reject(new Error('on purpose'));
    });
    expect(await settle(runMullvadAction(run, () => isWanted))).toBe(true);
    expect(run).toHaveBeenCalledTimes(1);
  });
});
