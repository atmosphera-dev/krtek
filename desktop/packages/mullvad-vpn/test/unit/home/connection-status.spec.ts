import { describe, expect, it } from 'vitest';

import {
  ConnectionStatus,
  getConnectionNames,
  getHeadline,
  getMascot,
  getMullvadStatus,
  getStatusTone,
  getTrafficNote,
  getWireGuardStatus,
} from '../../../src/renderer/features/home/utils';
import {
  ErrorStateCause,
  FirewallPolicyErrorType,
  TunnelState,
} from '../../../src/shared/daemon-rpc-types';

// The cases are those of Android's MainConnectionStatusTest.kt.
describe('Connection status', () => {
  const blockingError: TunnelState = {
    state: 'error',
    details: { cause: ErrorStateCause.startTunnelError },
  };
  const nonBlockingError: TunnelState = {
    state: 'error',
    details: {
      cause: ErrorStateCause.startTunnelError,
      blockingError: { type: FirewallPolicyErrorType.generic },
    },
  };

  it('should name the blocked connection for blocking errors', () => {
    const blocked = getMullvadStatus(blockingError);
    expect(blocked).toBe('blocked');

    for (const wireGuard of ['disconnected', 'connecting', 'connected'] as const) {
      expect(getHeadline(blocked, wireGuard)).toBe('blocked');
      expect(getConnectionNames(blocked, wireGuard)).toBe('mullvad');
    }

    const error = getMullvadStatus(nonBlockingError);
    expect(getHeadline(error, 'disconnected')).toBe('error');
    expect(getConnectionNames(error, 'disconnected')).toBeUndefined();
  });

  it('should prioritize connecting then connected in the headline', () => {
    expect(getHeadline('disconnected', 'disconnected')).toBe('disconnected');
    expect(getHeadline('connecting', 'disconnected')).toBe('connecting');
    expect(getHeadline('connected', 'connecting')).toBe('connecting');
    expect(getHeadline('connecting', 'connected')).toBe('connecting');
    expect(getHeadline('disconnected', 'connected')).toBe('connected');
    expect(getHeadline('connected', 'disconnected')).toBe('connected');
    expect(getHeadline('connected', 'connected')).toBe('connected');
  });

  it('should name connecting before connected connections', () => {
    expect(getConnectionNames('disconnected', 'disconnected')).toBeUndefined();
    expect(getConnectionNames('connected', 'disconnected')).toBe('mullvad');
    expect(getConnectionNames('disconnected', 'connected')).toBe('wireguard');
    expect(getConnectionNames('connected', 'connected')).toBe('mullvad-and-wireguard');
    expect(getConnectionNames('connecting', 'connected')).toBe('mullvad');
    expect(getConnectionNames('connected', 'connecting')).toBe('wireguard');
    expect(getConnectionNames('connecting', 'connecting')).toBe('mullvad-and-wireguard');
  });

  it('should follow what happens after disconnecting', () => {
    expect(getMullvadStatus({ state: 'disconnecting', details: 'nothing' })).toBe('disconnecting');
    expect(getMullvadStatus({ state: 'disconnecting', details: 'block' })).toBe('blocking');
    expect(getMullvadStatus({ state: 'disconnecting', details: 'reconnect' })).toBe('connecting');
  });

  it('should ignore the last carrier state when WireGuard is disabled', () => {
    expect(getWireGuardStatus(false, 'connected')).toBe('disconnected');
    expect(getWireGuardStatus(false, 'waiting-for-mullvad')).toBe('disconnected');
    expect(getWireGuardStatus(false, 'paused')).toBe('disconnected');
    expect(getWireGuardStatus(true, 'connected')).toBe('connected');
    expect(getWireGuardStatus(true, 'connecting')).toBe('connecting');
    expect(getWireGuardStatus(true, 'inactive')).toBe('disconnected');
    expect(getWireGuardStatus(true, undefined)).toBe('disconnected');
    expect(getWireGuardStatus(true, 'waiting-for-network')).toBe('waiting-for-network');
  });

  it('should label waiting WireGuard without changing the headline or note', () => {
    const waiting = getWireGuardStatus(true, 'waiting-for-mullvad');
    expect(waiting).toBe('waiting-for-mullvad');
    expect(getHeadline('disconnected', waiting)).toBe('disconnected');
    expect(getConnectionNames('disconnected', waiting)).toBeUndefined();
    expect(getTrafficNote('disconnected', waiting, false)).toBeUndefined();
    expect(getTrafficNote('disconnected', waiting, true)).toBeUndefined();
    expect(getWireGuardStatus(true, 'failed')).toBe('error');
    expect(getWireGuardStatus(true, 'keys-unavailable')).toBe('error');
  });

  it('should show a pause with or without Mullvad', () => {
    const paused = getWireGuardStatus(true, 'paused');
    expect(paused).toBe('paused');
    expect(getHeadline('disconnected', paused)).toBe('paused');
    expect(getConnectionNames('disconnected', paused)).toBe('wireguard');
    expect(getMascot('disconnected', paused).destination).toBe('disconnected');
    expect(getHeadline('connected', paused)).toBe('connected');
    expect(getConnectionNames('connected', paused)).toBe('mullvad');
    expect(getMascot('connected', paused).destination).toBe('mullvad');
    expect(getHeadline('error', paused)).toBe('error');
    expect(getTrafficNote('disconnected', paused, false)).toBeUndefined();
  });

  it('should never call unprotected ranges connected, connecting or disconnected', () => {
    for (const carrier of ['connected', 'connecting', 'inactive', undefined] as const) {
      const status = getWireGuardStatus(true, carrier, true);
      expect(status).toBe('unprotected');
      expect(getHeadline('disconnected', status, true)).toBe('unprotected');
      expect(getConnectionNames('disconnected', status)).toBeUndefined();
      expect(getTrafficNote('disconnected', status, false)).toBeUndefined();
      expect(getMascot('disconnected', status).destination).toBe('disconnected');
      const off = getWireGuardStatus(false, carrier, true);
      expect(off).toBe('disconnected');
      expect(getHeadline('disconnected', off, true)).toBe('unprotected');
    }
    expect(getHeadline('connecting', 'disconnected', true)).toBe('connecting');
    expect(getHeadline('connected', 'disconnected', true)).toBe('connected');
  });

  it('should explain other traffic only for WireGuard alone and a known lockdown setting', () => {
    expect(getTrafficNote('disconnected', 'connected', false)).toBe('direct');
    expect(getTrafficNote('disconnected', 'connected', true)).toBe('lockdown');
    expect(getTrafficNote('disconnected', 'connected', undefined)).toBeUndefined();
    expect(getTrafficNote('connected', 'connected', false)).toBeUndefined();
    expect(getTrafficNote('connecting', 'connected', false)).toBeUndefined();
    expect(getTrafficNote('blocked', 'connected', false)).toBeUndefined();
  });

  it('should color paused differently from everything else', () => {
    const tones: Record<ConnectionStatus, string> = {
      connected: 'positive',
      connecting: 'neutral',
      disconnected: 'negative',
      disconnecting: 'negative',
      blocking: 'negative',
      blocked: 'negative',
      error: 'negative',
      'waiting-for-mullvad': 'negative',
      'waiting-for-network': 'muted',
      paused: 'paused',
      unprotected: 'negative',
    };

    for (const [status, tone] of Object.entries(tones)) {
      expect(getStatusTone(status as ConnectionStatus), status).toBe(tone);
    }
  });
});
