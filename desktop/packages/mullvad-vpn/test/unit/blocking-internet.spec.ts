import { describe, expect, it } from 'vitest';

import { getUnblockAction, loginUnblocksInternet } from '../../src/renderer/features/home/utils';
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
  it('should only offer to unblock when blocking works', () => {
    const lockedDown = { state: 'disconnected', lockedDown: true } as const;

    expect(getUnblockAction(blocked, 'logged-out')).toBe('disconnect');
    expect(getUnblockAction(leaking, 'logged-out')).toBeUndefined();
    expect(getUnblockAction(lockedDown, 'logged-out')).toBe('turn-off-lockdown-mode');
    expect(getUnblockAction({ ...lockedDown, lockedDown: false }, 'logged-out')).toBeUndefined();
    expect(getUnblockAction({ state: 'connecting' }, 'logged-out')).toBeUndefined();
  });

  it('should only offer to unblock without an account', () => {
    for (const access of ['ready', 'out-of-time', 'device-removed'] as const) {
      expect(getUnblockAction(blocked, access), access).toBeUndefined();
      expect(getUnblockAction({ state: 'disconnected', lockedDown: true }, access)).toBeUndefined();
    }
  });

  it('should end when going to login, unless Mullvad is off already', () => {
    expect(loginUnblocksInternet('disconnected')).toBe(false);
    for (const status of ['blocked', 'blocking', 'connecting', 'connected', 'error'] as const) {
      expect(loginUnblocksInternet(status), status).toBe(true);
    }
  });
});
