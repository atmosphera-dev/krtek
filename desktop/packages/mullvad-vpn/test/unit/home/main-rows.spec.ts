import { describe, expect, it } from 'vitest';

import {
  getLocationRowKind,
  getMullvadRowStatus,
  getMullvadSwitch,
  getNotice,
  hasLiveConnection,
  isLocationRowEnabled,
  sortFeatures,
  updateFeatureRows,
} from '../../../src/renderer/features/home/utils';
import { FeatureIndicator } from '../../../src/shared/daemon-rpc-types';

describe('Mullvad rows', () => {
  it('should switch like Android when there is an account with time', () => {
    expect(getMullvadSwitch('connected', 'ready')).toEqual({
      checked: true,
      action: 'disconnect',
    });
    expect(getMullvadSwitch('connecting', 'ready')).toEqual({ checked: true, action: 'cancel' });
    expect(getMullvadSwitch('blocked', 'ready')).toEqual({ checked: true, action: 'disconnect' });
    expect(getMullvadSwitch('blocking', 'ready')).toEqual({ checked: true, action: 'disconnect' });
    expect(getMullvadSwitch('error', 'ready')).toEqual({ checked: true, action: 'dismiss' });
    expect(getMullvadSwitch('disconnected', 'ready')).toEqual({
      checked: false,
      action: 'connect',
    });
  });

  it('should not connect without a usable account but always allow switching off', () => {
    for (const access of ['logged-out', 'out-of-time', 'device-removed'] as const) {
      expect(getMullvadSwitch('disconnected', access).action, access).toBeUndefined();
      expect(getMullvadSwitch('blocked', access).action, access).toBe('disconnect');
      expect(getMullvadSwitch('connected', access).action, access).toBe('disconnect');
    }
  });

  it('should name the account problem only while Mullvad is off', () => {
    expect(getMullvadRowStatus('disconnected', 'out-of-time')).toBe('out-of-time');
    expect(getMullvadRowStatus('disconnected', 'device-removed')).toBe('device-removed');
    expect(getMullvadRowStatus('disconnected', 'logged-out')).toBe('disconnected');
    expect(getMullvadRowStatus('blocked', 'out-of-time')).toBe('blocked');
  });

  it('should replace the location with Log in only when logged out', () => {
    expect(getLocationRowKind('logged-out')).toBe('log-in');
    expect(getLocationRowKind('ready')).toBe('location');
    expect(getLocationRowKind('out-of-time')).toBe('location');
    expect(getLocationRowKind('device-removed')).toBe('location');

    expect(isLocationRowEnabled('logged-out')).toBe(true);
    expect(isLocationRowEnabled('ready')).toBe(true);
    expect(isLocationRowEnabled('out-of-time')).toBe(false);
    expect(isLocationRowEnabled('device-removed')).toBe(false);
  });

  it('should enable the connection rows only while connecting or connected', () => {
    expect(hasLiveConnection('connected')).toBe(true);
    expect(hasLiveConnection('connecting')).toBe(true);
    expect(hasLiveConnection('blocked')).toBe(false);
    expect(hasLiveConnection('disconnected')).toBe(false);
    expect(hasLiveConnection('disconnecting')).toBe(false);
  });
});

describe('Notice', () => {
  const base = {
    known: true,
    mullvad: 'disconnected',
    access: 'ready',
    hasNotification: false,
  } as const;

  it('should show nothing when there is nothing to say', () => {
    expect(getNotice(base)).toBeUndefined();
  });

  it('should show nothing until the state is known', () => {
    expect(
      getNotice({ ...base, known: false, access: 'out-of-time', hasNotification: true }),
    ).toBeUndefined();
  });

  it('should never hide that traffic might be leaking', () => {
    for (const access of ['ready', 'logged-out', 'out-of-time', 'device-removed'] as const) {
      expect(getNotice({ ...base, access, mullvad: 'error', hasNotification: true })).toEqual({
        type: 'notification',
      });
    }
  });

  it('should put unprotected ranges below a Mullvad error but above everything else', () => {
    const unprotected = { ...base, unprotected: true, wireGuardProblem: 'Not saved' };
    for (const mullvad of ['disconnected', 'connecting', 'blocked', 'connected'] as const) {
      for (const access of ['ready', 'logged-out', 'out-of-time', 'device-removed'] as const) {
        const input = { ...unprotected, mullvad, access, hasNotification: true };
        expect(getNotice(input), `${mullvad} ${access}`).toEqual({ type: 'ranges-unprotected' });
      }
    }
    const both = { ...base, mullvadProblem: 'Mullvad', wireGuardProblem: 'WireGuard' };
    expect(getNotice(both)).toEqual({ type: 'mullvad-problem', text: 'Mullvad' });
    expect(getNotice({ ...both, unprotected: true })).toEqual({ type: 'ranges-unprotected' });
    expect(getNotice({ ...unprotected, mullvad: 'error', hasNotification: true })).toEqual({
      type: 'notification',
    });
  });

  it('should put the account first', () => {
    const busy = { ...base, mullvad: 'connecting', hasNotification: true } as const;

    expect(getNotice({ ...busy, access: 'device-removed' })).toEqual({
      type: 'device-removed',
      unblocks: true,
    });
    expect(getNotice({ ...base, access: 'device-removed' })).toEqual({
      type: 'device-removed',
      unblocks: false,
    });
    expect(getNotice({ ...busy, access: 'out-of-time' })).toEqual({ type: 'out-of-time' });
  });

  it('should explain blocked traffic before other notifications', () => {
    const busy = { ...base, hasNotification: true } as const;

    expect(getNotice({ ...busy, mullvad: 'connecting' })).toEqual({ type: 'connecting' });
    expect(getNotice({ ...busy, mullvad: 'blocked' })).toEqual({ type: 'blocked' });
    expect(getNotice({ ...busy, trafficNote: 'lockdown' })).toEqual({
      type: 'traffic-note',
      note: 'lockdown',
    });
  });

  it('should let notifications go before the note about direct traffic', () => {
    expect(getNotice({ ...base, trafficNote: 'direct' })).toEqual({
      type: 'traffic-note',
      note: 'direct',
    });
    expect(getNotice({ ...base, trafficNote: 'direct', hasNotification: true })).toEqual({
      type: 'notification',
    });
  });
});

describe('Feature rows', () => {
  const { daita, multihop, quantumResistance, udp2tcp } = FeatureIndicator;

  it('should sort by priority without changing the input', () => {
    const features = [udp2tcp, daita, quantumResistance];
    expect(sortFeatures(features)).toEqual([daita, quantumResistance, udp2tcp]);
    expect(features).toEqual([udp2tcp, daita, quantumResistance]);
  });

  it('should keep every row in place when features go away', () => {
    const rows = updateFeatureRows([], [quantumResistance, daita]);
    expect(rows).toEqual([
      { feature: daita, active: true },
      { feature: quantumResistance, active: true },
    ]);
    expect(updateFeatureRows(rows, [])).toEqual([
      { feature: daita, active: false },
      { feature: quantumResistance, active: false },
    ]);
  });

  it('should add new features at the end', () => {
    const rows = updateFeatureRows([], [udp2tcp]);
    expect(updateFeatureRows(rows, [multihop, daita])).toEqual([
      { feature: udp2tcp, active: false },
      { feature: daita, active: true },
      { feature: multihop, active: true },
    ]);
  });
});
