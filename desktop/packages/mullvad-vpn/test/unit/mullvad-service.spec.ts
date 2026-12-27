import { describe, expect, it } from 'vitest';

import { isRunningState, isTurnedOffState } from '../../src/main/mullvad-service';

// Same states as in mullvad-daemon/src/mullvad_service.rs
describe('Mullvad service state', () => {
  it('should count a starting or stopping service as running', () => {
    for (const state of ['active', 'activating', 'reloading', 'deactivating', 'active\n']) {
      expect(isRunningState(state)).toBe(true);
    }
  });

  it('should not count a stopped or missing service as running', () => {
    for (const state of ['inactive', 'failed', 'unknown', '']) {
      expect(isRunningState(state)).toBe(false);
    }
  });
});

describe('Krtek service state', () => {
  it('should only count as turned off when it is neither running nor broken', () => {
    expect(isTurnedOffState('inactive\n')).toBe(true);
    for (const state of ['active', 'activating', 'deactivating', 'failed', 'unknown', '']) {
      expect(isTurnedOffState(state)).toBe(false);
    }
  });
});
