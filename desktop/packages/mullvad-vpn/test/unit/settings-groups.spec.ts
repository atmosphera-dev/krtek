import { describe, expect, it } from 'vitest';

import {
  canQuit,
  getSettingsGroups,
  getSettingsHeading,
  getSettingsTitle,
  getSettingsValueText,
  quitDisconnects,
  SettingsState,
} from '../../src/renderer/features/settings/utils';
import { RoutePath } from '../../src/shared/routes';

const state: SettingsState = {
  hasAccount: true,
  splitTunnelingSupported: true,
  daita: false,
  multihop: 'when-needed',
  wireGuard: true,
  splitDns: true,
  localNetworkSharing: true,
  development: false,
};

function rows(change: Partial<SettingsState> = {}) {
  return getSettingsGroups({ ...state, ...change }).flatMap((group) => group.rows);
}

function row(id: string, change?: Partial<SettingsState>) {
  return rows(change).find((row) => row.id === id)!;
}

const ids = (change?: Partial<SettingsState>) => rows(change).map(({ id }) => id);
const disabledIds = (change?: Partial<SettingsState>) =>
  rows(change)
    .filter(({ disabled }) => disabled)
    .map(({ id }) => id);

// Follows Android's SettingsGroupsTest.kt, except that rows are dimmed instead of left out.
describe('Settings groups', () => {
  it('should have the groups and rows of the design', () => {
    const groups = getSettingsGroups(state).map(({ id, rows }) => [
      getSettingsHeading(id),
      ...rows.map((row) => getSettingsTitle(row.id)),
    ]);

    expect(groups).toEqual([
      ['Mullvad', 'Mullvad settings', 'DAITA', 'Multihop', 'API access'],
      ['WireGuard', 'WireGuard settings', 'Split DNS'],
      ['VPN', 'Split tunneling', 'Local network sharing', 'Auto-connect & Lockdown mode'],
      ['Tools', 'Ping', 'DNS check'],
      ['Application', 'User interface settings', 'App info'],
      [undefined, 'Report a problem', 'FAQs & Guides', 'Privacy policy'],
    ]);
  });

  it('should keep every row without an account and dim what needs one', () => {
    expect(ids({ hasAccount: false })).toEqual(ids());
    expect(disabledIds()).toEqual([]);
    expect(disabledIds({ hasAccount: false })).toEqual([
      'mullvad-settings',
      'daita',
      'multihop',
      'split-tunneling',
    ]);
  });

  it('should dim split tunneling where the system does not have it', () => {
    expect(disabledIds({ splitTunnelingSupported: false })).toEqual(['split-tunneling']);
  });

  it('should show what is on', () => {
    const value = (id: string, change?: Partial<SettingsState>) => {
      const { value } = row(id, change);
      return value && getSettingsValueText(value);
    };

    expect(value('daita')).toBe('Off');
    expect(value('daita', { daita: true })).toBe('On');
    expect(value('multihop')).toBe('When needed');
    expect(value('multihop', { multihop: 'always' })).toBe('Always');
    expect(value('multihop', { multihop: 'never' })).toBe('Never');
    expect(value('wireguard-settings')).toBe('On');
    expect(value('wireguard-settings', { wireGuard: undefined })).toBeUndefined();
    expect(value('split-dns', { splitDns: false })).toBe('Off');
    expect(value('split-dns', { splitDns: 'needs-attention' })).toBe('Needs attention');
    expect(value('split-dns', { splitDns: undefined })).toBeUndefined();
    expect(value('local-network-sharing', { localNetworkSharing: false })).toBe('Off');
    expect(value('ping')).toBeUndefined();
  });

  it('should open pages in the app and support in the browser', () => {
    expect(row('ping').target).toEqual({ type: 'page', route: RoutePath.ping });
    expect(row('auto-connect').target).toEqual({ type: 'page', route: RoutePath.autoConnect });
    expect(row('report-a-problem').target).toEqual({ type: 'link', url: 'newIssue' });
    expect(row('faqs-and-guides').target).toEqual({ type: 'link', url: 'faq' });
  });

  it('should only have developer tools in development', () => {
    expect(ids()).not.toContain('developer-tools');
    expect(ids({ development: true })).toContain('developer-tools');
  });
});

describe('Quit button', () => {
  it('should disconnect while Mullvad or WireGuard is on', () => {
    expect(quitDisconnects('disconnected', false)).toBe(false);
    expect(quitDisconnects('disconnected', true)).toBe(true);
    for (const status of ['connected', 'connecting', 'blocked', 'error'] as const) {
      expect(quitDisconnects(status, false), status).toBe(true);
    }
  });

  it('should wait for the settings, but not for settings that never come', () => {
    expect(canQuit('loading', true, false)).toBe(false);
    expect(canQuit('loading', false, false)).toBe(true);
    for (const condition of ['unreadable', 'invalid', 'split-dns-invalid', 'ready'] as const) {
      expect(canQuit(condition, true, false), condition).toBe(true);
      expect(canQuit(condition, true, true), condition).toBe(false);
    }
  });
});
