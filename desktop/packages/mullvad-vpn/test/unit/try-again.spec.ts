import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { growingPauses, tryAgain } from '../../src/shared/try-again';

describe('Trying again', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('should wait longer each time, up to a limit', () => {
    const pauses = growingPauses(500, 3000);
    const first = Array.from({ length: 5 }, () => pauses.next().value);
    expect(first).toEqual([500, 1000, 2000, 3000, 3000]);
    expect(growingPauses(10, 5).next().value).toBe(5);
  });

  it('should go on after a failure and after no result, until there is one', async () => {
    const attempt = vi
      .fn<() => Promise<string | undefined>>()
      .mockRejectedValueOnce(new Error('on purpose'))
      .mockResolvedValueOnce(undefined)
      .mockResolvedValue('answer');
    const result = tryAgain(attempt, [10, 20, 30], () => true);
    await vi.advanceTimersByTimeAsync(29);
    expect(attempt).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(await result).toBe('answer');
    await vi.runAllTimersAsync();
    expect(attempt).toHaveBeenCalledTimes(3);
  });

  it('should end after the last pause', async () => {
    const attempt = vi.fn(() => Promise.reject(new Error('on purpose')));
    const result = tryAgain(attempt, [10, 20], () => true);
    await vi.runAllTimersAsync();
    expect(await result).toBeUndefined();
    expect(attempt).toHaveBeenCalledTimes(3);
  });

  it('should end when nobody wants the result any more', async () => {
    let isWanted = true;
    const attempt = vi.fn(() => Promise.resolve(undefined));
    const result = tryAgain(attempt, growingPauses(10, 10), () => isWanted);
    await vi.advanceTimersByTimeAsync(15);
    isWanted = false;
    await vi.runAllTimersAsync();
    expect(await result).toBeUndefined();
    expect(attempt).toHaveBeenCalledTimes(2);
  });
});
