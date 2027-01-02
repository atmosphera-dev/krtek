import { describe, expect, it } from 'vitest';

import { isTurnedOffState } from '../../src/main/krtek-service';

describe('Krtek service state', () => {
  it('should only count as turned off when it is neither running nor broken', () => {
    expect(isTurnedOffState('inactive\n')).toBe(true);
    for (const state of ['active', 'activating', 'deactivating', 'failed', 'unknown', '']) {
      expect(isTurnedOffState(state)).toBe(false);
    }
  });
});
