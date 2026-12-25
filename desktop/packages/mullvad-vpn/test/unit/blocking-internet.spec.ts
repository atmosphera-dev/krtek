import { describe, expect, it } from 'vitest';

import { isBlockingInternet } from '../../src/renderer/components/views/login/is-blocking-internet';
import { loginUnblocksInternet } from '../../src/renderer/features/home/utils';
import {
  ErrorStateCause,
  FirewallPolicyErrorType,
  TunnelState,
} from '../../src/shared/daemon-rpc-types';

const blocked: TunnelState = {
  state: 'error',
  details: { cause: ErrorStateCause.startTunnelError },
};
const leaking: TunnelState = {
  state: 'error',
  details: {
    cause: ErrorStateCause.startTunnelError,
    blockingError: { type: FirewallPolicyErrorType.generic },
  },
};

describe('Blocking the internet', () => {
  it('should only be claimed when it works', () => {
    expect(isBlockingInternet(blocked)).toBe(true);
    expect(isBlockingInternet(leaking)).toBe(false);
    expect(isBlockingInternet({ state: 'disconnected', lockedDown: true })).toBe(true);
    expect(isBlockingInternet({ state: 'disconnected', lockedDown: false })).toBe(false);
    expect(isBlockingInternet({ state: 'connecting' })).toBe(false);
  });

  it('should end when going to login, unless Mullvad is off already', () => {
    expect(loginUnblocksInternet('disconnected')).toBe(false);
    for (const status of ['blocked', 'blocking', 'connecting', 'connected', 'error'] as const) {
      expect(loginUnblocksInternet(status), status).toBe(true);
    }
  });
});
