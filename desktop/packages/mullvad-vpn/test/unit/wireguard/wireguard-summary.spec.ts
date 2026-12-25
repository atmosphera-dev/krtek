import { describe, expect, it } from 'vitest';

import { getNotice, getWireGuardRowLabel } from '../../../src/renderer/features/home/utils';
import { getWireGuardSummary } from '../../../src/renderer/features/wireguard/utils';
import { burrow, wireGuardTunnel } from '../private-networks/fixtures';

describe('WireGuard on the main screen', () => {
  it('should say nothing about a tunnel that is not there', () => {
    expect(getWireGuardSummary(undefined, undefined)).toEqual({});
  });

  it('should tell the ranges and the state of the tunnel', () => {
    const summary = getWireGuardSummary(wireGuardTunnel(), {
      revision: 1,
      state: { type: 'connected', lastHandshake: 0 },
    });
    expect(summary).toEqual({
      tunnel: { enabled: true, routedRanges: ['10.0.0.0/24'] },
      carrier: 'connected',
    });
    expect(getWireGuardRowLabel('connected', summary)).toBe('Connected');
  });

  it('should tell which network it is paused on', () => {
    const summary = getWireGuardSummary(wireGuardTunnel(), {
      revision: 1,
      state: { type: 'paused', reason: { type: 'wifi', wifiName: burrow } },
    });
    expect(getWireGuardRowLabel('paused', summary)).toBe('Paused on Burrow');
    // The switch is off, but the daemon has not reported yet.
    expect(getWireGuardRowLabel('disconnected', summary)).toBe('Disconnected');
    expect(getWireGuardRowLabel('paused', {})).toBe('Paused');
  });

  it('should answer what the user just did, unless traffic might be leaking', () => {
    const input = {
      known: true,
      mullvad: 'connecting',
      access: 'out-of-time',
      hasNotification: true,
    } as const;
    expect(getNotice(input)).toEqual({ type: 'out-of-time' });
    expect(getNotice({ ...input, wireGuardProblem: 'Not saved' })).toEqual({
      type: 'wireguard-problem',
      text: 'Not saved',
    });
    expect(getNotice({ ...input, mullvad: 'error', wireGuardProblem: 'Not saved' })).toEqual({
      type: 'notification',
    });
  });
});
