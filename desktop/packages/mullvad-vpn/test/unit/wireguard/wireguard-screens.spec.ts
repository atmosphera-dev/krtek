import { describe, expect, it } from 'vitest';

import { conditionsDraft } from '../../../src/renderer/features/private-networks/utils/conditions';
import {
  clearFields,
  conditionLists,
  endpointText,
  ignoredSettings,
  manualFieldLabel,
  manualFields,
  manualInputProgress,
  protocolName,
  readManualInput,
  reviewErrorText,
  valuesText,
} from '../../../src/renderer/features/wireguard/utils';
import { binaryName, burrow, shed } from '../private-networks/fixtures';

describe('Adding a WireGuard tunnel', () => {
  const filled = () => {
    const form = new FormData();
    for (const { name, required } of manualFields) {
      form.set(name, required ? `my ${name}` : '');
    }
    return form;
  };

  it('should have a label for all nine fields', () => {
    expect(manualFields).toHaveLength(9);
    expect(new Set(manualFields.map(({ name }) => manualFieldLabel(name))).size).toBe(9);
  });

  it('should mask exactly the keys that are secret', () => {
    const secrets = manualFields.filter(({ secret }) => secret).map(({ name }) => name);
    expect(secrets).toEqual(['privateKey', 'presharedKey']);
  });

  it('should read the form as it is', () => {
    const input = readManualInput(filled());
    expect(Object.keys(input).sort()).toEqual(manualFields.map(({ name }) => name).sort());
    expect(input.privateKey).toBe('my privateKey');
    expect(input.presharedKey).toBe('');
    expect(readManualInput(new FormData()).privateKey).toBe('');
  });

  it('should be complete with every required field', () => {
    expect(manualInputProgress(readManualInput(new FormData()))).toEqual({
      started: false,
      complete: false,
    });
    expect(manualInputProgress(readManualInput(filled()))).toEqual({
      started: true,
      complete: true,
    });
    for (const { name } of manualFields.filter(({ required }) => required)) {
      const form = filled();
      form.set(name, '  ');
      expect(manualInputProgress(readManualInput(form)).complete, name).toBe(false);
    }
  });

  it('should remember nothing but the progress', () => {
    const progress = manualInputProgress(readManualInput(filled()));
    expect(JSON.stringify(progress)).not.toContain('my ');
  });

  it('should empty every field when leaving', () => {
    const key = { value: 'secret' };
    const button = {};
    clearFields([key, button]);
    expect(key.value).toBe('');
    expect(button).toEqual({});
  });

  it('should show what was imported', () => {
    expect(endpointText({ endpointHost: 'vpn.example.net', endpointPort: 1 })).toBe(
      'vpn.example.net:1',
    );
    expect(endpointText({ endpointHost: '2001:db8::1', endpointPort: 1 })).toBe('[2001:db8::1]:1');
    expect(endpointText({ endpointHost: '[2001:db8::1]', endpointPort: 1 })).toBe(
      '[2001:db8::1]:1',
    );
    expect(protocolName({ amneziaWg: false })).toBe('WireGuard');
    expect(protocolName({ amneziaWg: true })).toBe('AmneziaWG');
    expect(valuesText(['a', 'b'])).toBe('a, b');
    expect(valuesText([])).toBe('None');
    const ignored = ['Table', 'PostUp', 'PostUp'].map((key, line) => ({
      section: 'Interface',
      key,
      line,
    }));
    expect(ignoredSettings({ ignored })).toEqual(['Table', 'PostUp']);
  });

  it('should not advise to try again when the import is gone', () => {
    const expired = 'This review expired. Cancel and import the configuration again.';
    expect(reviewErrorText('preview-expired', 'Try again.')).toBe(expired);
    expect(reviewErrorText('policy-changed', 'Try again.')).toBe(expired);
    expect(reviewErrorText('unexpected', 'Try again.')).toBe('Try again.');
    expect(reviewErrorText(undefined, undefined)).toBeUndefined();
  });
});

describe('Auto-switch lists', () => {
  const draft = conditionsDraft({
    enabled: true,
    mode: 'pause-on-match',
    wifiNames: [burrow, binaryName],
    cidrs: ['10.20.0.0/24'],
  });

  it('should keep the exact names behind what is shown', () => {
    const { wifi } = conditionLists({ draft });
    expect(wifi.entries).toEqual([
      { id: burrow, text: 'Burrow' },
      { id: binaryName, text: binaryName },
    ]);
  });

  it('should offer the current network when it is known and not in the list', () => {
    const away = conditionLists({
      draft,
      currentWifi: shed,
      currentSubnet: '192.168.1.0/24',
    });
    expect(away.wifi).toMatchObject({
      addCurrentText: 'Add current Wi-Fi (Shed)',
      canAddCurrent: true,
    });
    expect(away.ranges).toMatchObject({
      addCurrentText: 'Add current subnet (192.168.1.0/24)',
      canAddCurrent: true,
    });

    const listed = conditionLists({
      draft,
      currentWifi: burrow,
      currentSubnet: '10.20.0.0/24',
    });
    expect(listed.wifi.canAddCurrent).toBe(false);
    expect(listed.ranges.canAddCurrent).toBe(false);
  });

  it('should tell names apart that look the same', () => {
    // A control character is shown as the replacement character, which is a name of its own.
    const [control, replacement] = ['410142', '41efbfbd42'];
    const { wifi } = conditionLists({
      draft: conditionsDraft({ ...draft.conditions, wifiNames: [control] }),
      currentWifi: replacement,
    });
    expect(wifi.addCurrentText).toBe(`Add current Wi-Fi (${wifi.entries[0].text})`);
    expect(wifi.canAddCurrent).toBe(true);
  });

  it('should keep the buttons without a network', () => {
    const { wifi, ranges } = conditionLists({ draft });
    expect(wifi).toMatchObject({ addCurrentText: 'Add current Wi-Fi', canAddCurrent: false });
    expect(ranges).toMatchObject({ addCurrentText: 'Add current subnet', canAddCurrent: false });
  });
});
