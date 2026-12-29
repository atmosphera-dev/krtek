import { describe, expect, it } from 'vitest';

import { previewConditions } from '../../../src/renderer/features/private-networks/utils/conditions';
import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import {
  selectPath,
  splitDnsDraftFrom,
} from '../../../src/renderer/features/private-networks/utils/split-dns-draft';
import { splitDnsFields } from '../../../src/renderer/features/private-networks/utils/split-dns-fields';
import {
  blockedRangesText,
  conditionsRow,
  currentNetworkText,
  deleteTunnelErrorText,
  domainHelp,
  enableRulesText,
  forwardingText,
  futureConditionsText,
  importSaveErrorText,
  liveConditionsText,
  localGuardText,
  pausedText,
  problemText,
  ruleLabel,
  ruleStateText,
  splitDnsRowText,
  splitDnsStateText,
  splitDnsUsedOnText,
  tunnelScopeText,
  unprotectedText,
  wireGuardStatusText,
} from '../../../src/renderer/features/private-networks/utils/texts';
import {
  dnsServerText,
  dnsStatusDetail,
  dnsStatusText,
  millisecondsText,
  pingAverageText,
  pingCountsText,
  pingProbeText,
  routeDetails,
  routeTitle,
} from '../../../src/renderer/features/tools/utils/texts';
import {
  BlockedDnsReason,
  CurrentNetwork,
  DnsCheckAnswer,
  LocalForwarding,
  LocalNetworkStatus,
  WireGuardState,
} from '../../../src/shared/private-networks/types';
import {
  burrow,
  localNetworkAccess,
  localRule,
  otherRuleId,
  toolRoute,
  tunnelId,
  wireGuardTunnel,
} from './fixtures';

const wifi: CurrentNetwork = {
  transport: 'wifi',
  wifiName: burrow,
  addresses: ['192.168.1.23/24'],
};
const conditions = {
  enabled: true,
  mode: 'pause-on-match',
  wifiNames: [burrow],
  cidrs: ['10.20.0.0/24'],
} as const;

describe('WireGuard texts', () => {
  const tunnel = wireGuardTunnel({
    conditions: { ...conditions, wifiNames: [burrow], cidrs: ['10.20.0.0/24'] },
  });
  const paused: WireGuardState = { type: 'paused', reason: { type: 'wifi', wifiName: burrow } };
  const status = (state: WireGuardState, network?: CurrentNetwork) => ({
    revision: 1,
    state,
    network,
  });

  it('should describe the tunnel as in the mocks', () => {
    const text = (state: WireGuardState, now = 0) =>
      wireGuardStatusText(tunnel, status(state), now);
    const connected: WireGuardState = { type: 'connected', lastHandshake: 1000 };
    expect(text(connected, 8999)).toBe('Connected. Last handshake 7 s ago');
    expect(text(connected, 1000 + 119_000)).toBe('Connected. Last handshake 1 min ago');
    expect(text(connected, 1000 + 7_200_000)).toBe('Connected. Last handshake 2 h ago');
    // The clocks of the daemon and the app are the same, but a second can start in between.
    expect(text(connected, 0)).toBe('Connected. Last handshake 0 s ago');
    expect(text(paused)).toBe('Paused on Burrow');
    expect(text({ type: 'waiting-for-mullvad' })).toBe('Waiting for Mullvad');
    expect(wireGuardStatusText({ ...tunnel, enabled: false }, status(paused), 0)).toBe('Off');
    const damaged = status({ type: 'keys-unavailable' });
    for (const enabled of [false, true]) {
      expect(wireGuardStatusText({ ...tunnel, enabled }, damaged, 0)).toBe(
        'The keys of this tunnel are gone or damaged. Import the configuration again.',
      );
    }
    expect(text({ type: 'connecting' })).toBe('Connecting...');
    // The daemon is asked again.
    expect(wireGuardStatusText(tunnel, undefined, 0)).toBe('Connecting...');
  });

  it('should say what keeps the tunnel from connecting', () => {
    const unreadable = { ...status({ type: 'connecting' }), problem: 'keys-unreadable' as const };
    expect(wireGuardStatusText(tunnel, unreadable, 0)).toBe(
      'The keys of this tunnel can’t be read now. Krtek keeps trying.',
    );
    expect(wireGuardStatusText({ ...tunnel, enabled: false }, unreadable, 0)).toBe('Off');
    for (const state of [{ type: 'connecting' }, { type: 'failed' }] as const) {
      const silent = { ...status(state), problem: 'no-answer' as const };
      expect(wireGuardStatusText(tunnel, silent, 0)).toBe(
        'No answer from the server. Krtek keeps trying.',
      );
    }
    expect(wireGuardStatusText(tunnel, status({ type: 'failed' }), 0)).toBe(
      'Can’t start the tunnel. Krtek keeps trying.',
    );
  });

  it('should say why it waits when the daemon knows no networks', () => {
    const waiting = status({ type: 'waiting-for-network' });
    expect(wireGuardStatusText(tunnel, waiting, 0)).toBe('Waiting for network');
    expect(wireGuardStatusText(tunnel, waiting, 0, false)).toBe(
      'Waiting. Conditions are not available yet.',
    );
  });

  it('should not call a tunnel connected or blocked while its ranges are not protected', () => {
    const connected = status({ type: 'connected', lastHandshake: 1 });
    expect(wireGuardStatusText(tunnel, connected, 0, true, true)).toBe('Not protected');
    const off = { ...tunnel, enabled: false };
    expect(wireGuardStatusText(off, connected, 0, true, true)).toBe('Off');
    expect(tunnelScopeText(false)).toMatch(/its traffic is blocked/);
    expect(tunnelScopeText(true)).toMatch(/^Not protected/);
  });

  it('should name the ranges that are only blocked', () => {
    const text = (ranges: string[]) => blockedRangesText(ranges, ['192.168.0.0/16', 'fd60::/64']);
    expect(text(['192.168.50.0/24'])).toBeUndefined();
    expect(text(['192.168.50.0/24', '10.1.0.0/16', 'fd50::/64'])).toBe(
      'Not in the Allowed IPs of the tunnel, so only blocked: 10.1.0.0/16, fd50::/64',
    );
    // 48 pieces are left of it.
    expect(text(['fd60::/16'])).toMatch(/: (\S+, ){4}\.\.\.$/);
  });

  it('should name what it is paused on', () => {
    expect(pausedText({ type: 'range', cidr: '10.20.0.0/24' }, wifi)).toBe(
      'Paused on 10.20.0.0/24',
    );
    expect(pausedText({ type: 'no-match' }, wifi)).toBe('Paused on Burrow');
    expect(pausedText({ type: 'no-match' }, { transport: 'ethernet', addresses: [] })).toBe(
      'Paused on this network',
    );
    expect(pausedText({ type: 'unknown' }, undefined)).toBe('Paused on this network');
  });

  it('should summarize the conditions', () => {
    const row = (state: WireGuardState, change = {}) =>
      conditionsRow({ ...tunnel, ...change }, status(state, wifi));
    expect(row({ type: 'connected', lastHandshake: 1 })).toEqual({
      text: 'Active / 2 conditions',
      paused: false,
    });
    expect(row(paused)).toEqual({ text: 'Paused on Burrow', paused: true });
    expect(row({ type: 'connecting' }).text).toBe('2 conditions');
    expect(row(paused, { enabled: false }).text).toBe('WireGuard off');
    expect(row(paused, { conditions: { ...conditions, enabled: false } }).text).toBe('Off');
    const one = { conditions: { ...conditions, cidrs: [] } };
    expect(row({ type: 'connecting' }, one).text).toBe('1 condition');
  });

  it('should tell what happens on this network now and after saving', () => {
    const ethernet: CurrentNetwork = { transport: 'ethernet', addresses: ['192.168.1.40/24'] };
    expect(currentNetworkText(wifi)).toBe('Currently on Burrow (192.168.1.23/24)');
    expect(currentNetworkText(ethernet)).toBe('Currently on Ethernet (192.168.1.40/24)');
    expect(currentNetworkText(undefined)).toBe('Waiting for network');
    const connected: WireGuardState = { type: 'connected', lastHandshake: 1 };
    const onWifi = previewConditions(tunnel.conditions, wifi);
    const onEthernet = previewConditions(tunnel.conditions, ethernet);
    expect(liveConditionsText(tunnel, paused, onWifi)).toBe('WireGuard paused');
    expect(liveConditionsText(tunnel, connected, onEthernet)).toBe('No match / WireGuard active');
    expect(futureConditionsText(onWifi, tunnel)).toBe('After saving: WireGuard will pause');
    expect(futureConditionsText(onEthernet, tunnel)).toBe('After saving: WireGuard will connect');
    expect(futureConditionsText(onEthernet, { ...tunnel, routeThroughMullvad: true })).toBe(
      'After saving: WireGuard can connect through Mullvad',
    );
  });
});

// The same cases as Android's LocalForwardingStatusTest.
describe('Texts about what was not saved', () => {
  it('should give the reason where the user tried it', () => {
    const full = 'Not saved: the disk is full. The settings from before still apply.';
    expect(problemText('disk-full')).toBe(full);
    expect(importSaveErrorText('disk-full')).toBe(full);
    expect(deleteTunnelErrorText('disk-full')).toBe('Not deleted: the disk is full.');
    expect(importSaveErrorText('range-used-twice')).toBe(problemText('range-is-local'));
    const away = 'Krtek’s service does not answer. This may not be saved.';
    expect(importSaveErrorText('unavailable')).toBe(away);
    expect(problemText('service-away')).toBe(away);
  });

  it('should never ask for another try that can not help', () => {
    const problems = ['disk-full', 'disk-not-writable', 'range-used-twice'] as const;
    for (const problem of [...problems, 'service-away', 'save-failed'] as const) {
      expect(problemText(problem)).not.toMatch(/again/i);
    }
  });
});

describe('Local network texts', () => {
  const rule = localRule();
  const status = (forwarding: LocalForwarding): LocalNetworkStatus => ({
    revision: 1,
    observerAvailable: true,
    forwarding,
    connectedWifi: { type: 'unknown', reason: 'pending' },
    rules: [],
  });
  const policy = localNetworkAccess({ enabled: true, rules: [rule] });

  it('should say what is missing before rules can work', () => {
    const off = (change = {}) => forwardingText({ ...policy, ...change }, status('off'));
    expect(off({ enabled: false })).toMatch(/^Local delivery is off\. Turn on/);
    expect(off({ rules: [] })).toBe('Add a rule to start local delivery.');
    expect(off({ rules: [{ ...rule, enabled: false }] })).toBe(
      'Enable a rule to start local delivery.',
    );
    expect(off()).toBe('Local delivery is off.');
  });

  it('should not promise anything that the daemon has not reported', () => {
    const unavailable = 'Local forwarding is not available in this version yet.';
    expect(forwardingText(policy, undefined)).toBeUndefined();
    expect(forwardingText(policy, status('unknown'))).toBeUndefined();
    expect(enableRulesText(undefined)).not.toContain(unavailable);
    expect(forwardingText(policy, status('not-available'))).toBe(unavailable);
    expect(enableRulesText(status('not-available'))).toContain(unavailable);
    expect(enableRulesText(status('off'))).toMatch(
      /^Krtek delivers .*\n\nWhile Mullvad is disconnected/,
    );
    expect(ruleStateText(undefined)).toBe('Waiting for rule status');
    expect(ruleStateText({ type: 'forwarding' })).toBe('Forwarding');
    expect(ruleStateText({ type: 'inactive', reason: 'different-wifi' })).toBe(
      'Connected to a different Wi-Fi',
    );
  });

  it('should say when leaving a network is only noticed afterwards', () => {
    expect(localGuardText(undefined)).toBeUndefined();
    expect(localGuardText('closed')).toBe('');
    expect(localGuardText('system')).toBe('');
    expect(localGuardText('best-effort')).toMatch(/^Best effort: this system/);
    expect(localGuardText('several-cables')).toMatch(/^Best effort: with several cables/);
  });

  it('should say first that ranges are not protected', () => {
    for (const forwarding of [
      'unknown',
      'not-available',
      'off',
      'active',
      'paused',
      'failed',
    ] as const) {
      const unprotected = { ...status(forwarding), unprotected: 'interrupted' } as const;
      expect(forwardingText(policy, unprotected)).toBe(unprotectedText());
      expect(forwardingText({ ...policy, enabled: false }, unprotected)).toBe(unprotectedText());
    }
  });

  it('should label a rule by its name and network', () => {
    expect(ruleLabel(rule)).toBe('Home - Wi-Fi: Burrow');
    expect(ruleLabel({ ...rule, name: '', wifiNames: [] })).toBe(
      'Unnamed rule - Any Wi-Fi or wired network',
    );
    expect(splitDnsUsedOnText(rule)).toBe('Used on Wi-Fi: Burrow');
  });
});

describe('Split DNS texts', () => {
  const rule = localRule();
  const draft = splitDnsDraftFrom({
    enabled: true,
    suffixes: ['home.arpa.'],
    resolver: '192.168.1.1',
    localRuleId: rule.id,
  });

  it('should describe the fields', () => {
    const tunnel = wireGuardTunnel({ enabled: false });
    const automatic = selectPath(draft, 'automatic', tunnelId, true);
    const fields = splitDnsFields(automatic, [rule], tunnel, ['automatic', 'tunnel', 'local']);
    expect(fields).toMatchObject({
      domains: [{ problemText: undefined, help: 'Includes subdomains, like nas.home.arpa.' }],
      selectedPath: 'automatic',
      pathHelp: 'Use the local network at home and WireGuard when away.',
      tunnelIsOff: true,
      showRules: true,
      canChooseRule: true,
      rules: [{ id: rule.id, text: 'Home - Wi-Fi: Burrow' }],
      selectedRuleId: rule.id,
      ruleIsOff: false,
      ruleProblemText: undefined,
    });
    expect(fields.paths.map(({ text }) => text)).toEqual([
      'Automatic',
      'WireGuard tunnel',
      'Local network directly',
    ]);
  });

  it('should ask for what is missing', () => {
    const lost = { ...draft, path: 'tunnel' as const, tunnelId: otherRuleId };
    expect(splitDnsFields(lost, [rule], undefined, ['local'])).toMatchObject({
      selectedPath: undefined,
      pathProblemText: 'Choose a WireGuard tunnel.',
    });
    const elsewhere = { ...draft, resolver: '10.0.0.1', domains: [createRow('a b')] };
    expect(splitDnsFields(elsewhere, [rule], undefined, ['local'])).toMatchObject({
      domains: [{ problemText: 'Enter a domain, like home.arpa.', help: undefined }],
      canChooseRule: false,
      ruleProblemText: 'No local rule includes this IP.',
    });
    expect(domainHelp('')).toBe('Includes subdomains, like nas.home.arpa.');
    expect(splitDnsRowText('split-dns-invalid', true)).toBe('Needs attention');
    expect(splitDnsRowText('ready', true)).toBe('On');
  });

  it('should say what keeps it from being used', () => {
    expect(splitDnsStateText('port-in-use')).toMatch(/uses port 53, so system DNS is unchanged$/);
    expect(splitDnsStateText('failed')).toMatch(/^Failed, trying again/);
    expect(splitDnsStateText('changing')).toBe('Changing');
    for (const state of ['off', 'active', undefined] as const) {
      expect(splitDnsStateText(state)).toBeUndefined();
    }
    expect(splitDnsRowText('ready', true, 'failed')).toBe('Needs attention');
    expect(splitDnsRowText('ready', true, 'active')).toBe('On');
  });

  it('should say why a DNS server is blocked', () => {
    const texts: Array<[BlockedDnsReason, string]> = [
      [
        { type: 'same-domain', domain: 'lab.home.arpa' },
        'On, but a DNS server is blocked: it is also set for lab.home.arpa',
      ],
      [
        { type: 'one-label', entry: 'nas' },
        'On, but a DNS server is blocked: ResolveUnicastSingleLabel=yes would send it "nas"',
      ],
      [
        { type: 'earlier-lookups' },
        'On, but a DNS server is blocked for two minutes: earlier lookups could still reach it',
      ],
    ];
    for (const [reason, text] of texts) {
      const blocked = [reason];
      expect(splitDnsStateText('active', blocked)).toBe(text);
      expect(splitDnsStateText('changing', blocked)).toBe('Changing');
      expect(splitDnsRowText('ready', true, 'active', blocked)).toBe('Needs attention');
    }
    expect(splitDnsStateText('active', [])).toBeUndefined();
  });
});

describe('Tool texts', () => {
  it('should show how traffic left, as in the mocks', () => {
    const viaTunnel = toolRoute({
      kind: 'wireguard',
      range: '192.168.0.0/16',
      transport: 'wifi',
      wifiName: 'Hotel guest',
      interfaceName: 'wlp2s0',
    });
    expect(routeTitle(viaTunnel)).toBe('WireGuard tunnel');
    expect(routeDetails(viaTunnel)).toEqual([
      { text: 'Routed range: 192.168.0.0/16', error: false },
      { text: 'Wi-Fi: Hotel guest (wlp2s0)', error: false },
    ]);
    const blocked = { ...viaTunnel, kind: 'blocked', blockReason: 'wireguard-off' } as const;
    expect(routeDetails(blocked)).toEqual([
      { text: 'Routed range: 192.168.0.0/16', error: false },
      { text: 'Nothing sent. WireGuard is off.', error: true },
    ]);
    expect(routeDetails({ ...blocked, blockReason: 'not-in-allowed-ips' })).toEqual([
      { text: 'Routed range: 192.168.0.0/16', error: false },
      { text: 'Nothing sent. Not in the Allowed IPs of the tunnel.', error: true },
    ]);
    const cable = toolRoute({
      transport: 'ethernet',
      interfaceName: 'enp3s0',
      suffix: 'home.arpa.',
    });
    expect(routeDetails(cable).map(({ text }) => text)).toEqual([
      'Split DNS: home.arpa',
      'Ethernet: enp3s0',
    ]);
    const refused = toolRoute({
      kind: 'blocked',
      blockReason: 'split-dns-unavailable',
      suffix: 'home.arpa.',
    });
    expect(routeDetails(refused)).toEqual([
      {
        text: 'Split DNS matched home.arpa. Neither the local network nor WireGuard is active.',
        error: true,
      },
    ]);
  });

  it('should tell a refusal by the app from one by the server', () => {
    const answer: DnsCheckAnswer = {
      ipv6: false,
      outcome: 'response',
      responseCode: 2,
      addresses: [],
      latencyMs: 12,
      server: '192.0.2.53',
      route: toolRoute({ kind: 'system-dns' }),
    };
    const route = toolRoute({ kind: 'blocked', blockReason: 'split-dns-unavailable' });
    expect(dnsStatusText(answer)).toBe('SERVFAIL');
    expect(dnsStatusDetail(answer)).toBe('The server could not answer.');
    expect(dnsStatusDetail({ ...answer, route })).toBe('No route to the split DNS server.');
    const silent = { ...answer, responseCode: undefined };
    expect(dnsStatusText({ ...silent, outcome: 'blocked' })).toBe('Blocked');
    expect(dnsStatusText({ ...silent, outcome: 'timeout' })).toBe('Timeout');
    expect(dnsStatusText({ ...answer, responseCode: 4 })).toBe('DNS response code 4');
    expect(dnsServerText({ route })).toBe('None - no query sent');
    expect(dnsServerText({ route: answer.route })).toBe('Not reported');
  });

  it('should summarize a ping', () => {
    expect(millisecondsText(21.64, 'en')).toBe('21.6 ms');
    expect(millisecondsText(24, 'en')).toBe('24 ms');
    expect(millisecondsText(14.2, 'sv-rö')).toBe('14,2 ms');
    expect(pingProbeText({ outcome: 'timeout', sent: true })).toEqual({
      text: 'Timeout',
      error: true,
    });
    const summary = { sent: 4, received: 4, loss: 0, averageMs: 22.5 };
    expect(pingCountsText(summary)).toBe('4 sent / 4 received / 0% loss');
    expect(pingAverageText(summary, 'en')).toBe('avg 22.5 ms');
    expect(pingCountsText({ sent: 0, received: 0 })).toBe('0 sent');
    expect(pingAverageText({ sent: 0, received: 0 })).toBeUndefined();
    expect(pingAverageText({ sent: 1, received: 0, loss: 100 })).toBe('No replies');
  });
});
