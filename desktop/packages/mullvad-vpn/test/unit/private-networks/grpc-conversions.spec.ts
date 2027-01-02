import * as grpc from '@grpc/grpc-js';
import fs from 'fs';
import { Empty } from 'google-protobuf/google/protobuf/empty_pb.js';
import * as grpcTypes from 'management-interface/management-interface/grpc-types';
import path from 'path';
import { describe, expect, it } from 'vitest';

import {
  convertFromDnsCheckAnswer,
  convertFromImportPreview,
  convertFromImportResult,
  convertFromLocalNetworkAccess,
  convertFromLocalNetworkStatus,
  convertFromToolRoute,
  convertFromWireGuardStatus,
  convertToDeleteTunnelError,
  convertToImportConfirmation,
  convertToImportError,
  convertToLocalNetworkAccess,
  convertToManualImport,
  convertToPolicyChangeError,
  convertToSupport,
  convertToToolError,
} from '../../../src/main/private-networks/grpc-conversions';
import { PolicyStore } from '../../../src/main/private-networks/policy-store';
import { importErrorText } from '../../../src/renderer/features/private-networks/utils/texts';
import { ImportError, LocalNetworkAccess } from '../../../src/shared/private-networks/types';
import { binaryName, burrow, ruleId, secretRef, tunnelId } from './fixtures';

const publicKey = Uint8Array.from({ length: 32 }, () => 9);

function storedTunnel() {
  const tunnel = new grpcTypes.HomeTunnel();
  tunnel.setId(tunnelId);
  tunnel.setSecretRef(secretRef);
  tunnel.setEnabled(true);
  tunnel.setAddressesList(['10.0.0.2/24']);
  // Duplicates are kept, since the comparison is exact.
  tunnel.setRoutedPrefixesList(['10.3.0.0/16', '10.3.0.0/16']);
  tunnel.setPeerAllowedIpsList(['0.0.0.0/0']);
  tunnel.setPeerPublicKey(publicKey);
  tunnel.setEndpointHost('home.example');
  tunnel.setEndpointPort(51820);
  tunnel.setPersistentKeepalive(0);
  tunnel.setDnsServersList(['10.0.0.1']);
  const conditions = new grpcTypes.HomeConditions();
  conditions.setEnabled(true);
  conditions.setMode(grpcTypes.HomeConditions.Mode.CONNECT_ONLY_ON_MATCH);
  conditions.setSsidHexList([binaryName]);
  conditions.setCidrsList(['192.168.1.0/24']);
  tunnel.setConditions(conditions);
  return tunnel;
}

function storedPolicy() {
  const rule = new grpcTypes.LocalBypassRule();
  rule.setId(ruleId);
  rule.setName('Home');
  rule.setEnabled(true);
  rule.setCidrsList(['192.168.1.0/24']);
  rule.setSsidIdsList([Uint8Array.of(255, 0, 254)]);
  const splitDns = new grpcTypes.SplitDnsPolicy();
  splitDns.setEnabled(true);
  splitDns.setSuffixesList(['.HOME.', 'home', '*.wrong']);
  splitDns.setHomeResolver('fd71:7274:656b:10::53');
  splitDns.setLocalRuleId(ruleId);
  const association = new grpcTypes.TunnelDnsAssociation();
  association.setProfileId(tunnelId);
  splitDns.setHomeTunnel(association);
  splitDns.setPathMode(grpcTypes.SplitDnsPathMode.SPLIT_DNS_PATH_MODE_AUTOMATIC);
  const policy = new grpcTypes.LocalNetworkAccess();
  policy.setEnabled(true);
  policy.setSkipLocalRulesForExcludedApps(false);
  policy.setRulesList([rule]);
  policy.setSplitDns(splitDns);
  policy.setHomeTunnelsList([storedTunnel()]);
  policy.setSupportsSplitDnsPathModes(true);
  return policy;
}

function storedSettings(policy?: grpcTypes.LocalNetworkAccess) {
  const settings = new grpcTypes.Settings();
  settings.setLocalNetworkAccess(policy);
  return settings;
}

function read(policy: grpcTypes.LocalNetworkAccess): LocalNetworkAccess {
  const reading = convertFromLocalNetworkAccess(policy);
  if (reading === 'unreadable') {
    throw new Error('Expected readable settings');
  }
  return reading;
}

describe('Local network settings', () => {
  it('should read every field', () => {
    expect(read(storedPolicy())).toEqual({
      snapshot: expect.stringMatching(/^[0-9a-f]{64}$/),
      enabled: true,
      skipLocalRulesForExcludedApps: false,
      supportsSplitDnsPaths: true,
      rules: [
        {
          id: ruleId,
          name: 'Home',
          enabled: true,
          cidrs: ['192.168.1.0/24'],
          wifiNames: [binaryName],
        },
      ],
      splitDns: {
        enabled: true,
        suffixes: ['.HOME.', 'home', '*.wrong'],
        resolver: 'fd71:7274:656b:10::53',
        localRuleId: ruleId,
        tunnel: { id: tunnelId },
        path: 'automatic',
      },
      tunnels: [
        {
          id: tunnelId,
          importId: expect.stringMatching(/^[0-9a-f]{64}$/),
          enabled: true,
          routeThroughMullvad: false,
          routedPrefixes: ['10.3.0.0/16', '10.3.0.0/16'],
          peerAllowedIps: ['0.0.0.0/0'],
          addresses: ['10.0.0.2/24'],
          endpointHost: 'home.example',
          endpointPort: 51820,
          persistentKeepalive: 0,
          mtu: undefined,
          amneziaWg: false,
          dnsServers: ['10.0.0.1'],
          conditions: {
            enabled: true,
            mode: 'connect-only-on-match',
            wifiNames: [binaryName],
            cidrs: ['192.168.1.0/24'],
          },
        },
      ],
    });
  });

  it('should read missing settings as the defaults', () => {
    const expected = {
      enabled: false,
      rules: [],
      tunnels: [],
      skipLocalRulesForExcludedApps: true,
      splitDns: { enabled: false, suffixes: [] },
      supportsSplitDnsPaths: false,
    };
    expect(convertFromLocalNetworkAccess(undefined)).toMatchObject(expected);
    expect(convertFromLocalNetworkAccess(new grpcTypes.LocalNetworkAccess())).toMatchObject(
      expected,
    );
  });

  it('should not give the public key or the key reference to the user interface', () => {
    const shown = JSON.stringify(read(storedPolicy()));
    expect(shown).not.toContain(Buffer.from(publicKey).toString('base64'));
    expect(shown).not.toContain(secretRef);
  });

  it('should tell another import of a tunnel from a change of it', () => {
    const importId = (change: (tunnel: grpcTypes.HomeTunnel) => unknown) => {
      const policy = storedPolicy();
      change(policy.getHomeTunnelsList()[0]);
      return read(policy).tunnels[0].importId;
    };
    const first = importId(() => undefined);
    expect(importId((tunnel) => tunnel.setEnabled(false))).toBe(first);
    expect(importId((tunnel) => tunnel.setRoutedPrefixesList([]))).toBe(first);
    // The daemon keeps the ID of the tunnel, and the server can be the same one.
    expect(importId((tunnel) => tunnel.setSecretRef(ruleId))).not.toBe(first);
  });

  it('should report settings that it does not understand instead of showing them as off', () => {
    const changes: Array<(policy: grpcTypes.LocalNetworkAccess) => unknown> = [
      (policy) => policy.getRulesList()[0].setCidrsList(['8.8.8.0/24']),
      (policy) => policy.getRulesList()[0].setId('1-1-1-1-1'),
      (policy) => policy.getRulesList()[0].setSsidIdsList([new Uint8Array(33)]),
      (policy) => policy.getSplitDns()!.setHomeResolver('router.home'),
      (policy) => policy.getSplitDns()!.setHomeResolver(''),
      (policy) => policy.getSplitDns()!.setLocalRuleId('home'),
      (policy) => policy.getSplitDns()!.setPathMode(99 as grpcTypes.SplitDnsPathMode),
      (policy) => policy.getHomeTunnelsList()[0].setPeerPublicKey(new Uint8Array(31)),
      (policy) => policy.getHomeTunnelsList()[0].setRoutedPrefixesList(['home']),
      (policy) => policy.getHomeTunnelsList()[0].setDnsServersList(['home']),
      (policy) => policy.getHomeTunnelsList()[0].setEndpointPort(65536),
      (policy) => policy.getHomeTunnelsList()[0].getConditions()!.setSsidHexList(['xyz']),
    ];
    for (const change of changes) {
      const policy = storedPolicy();
      change(policy);
      expect(convertFromLocalNetworkAccess(policy), change.toString()).toBe('unreadable');
    }
  });

  it('should keep what the user interface can not see when saving', () => {
    const stored = storedPolicy();
    const policy = read(stored);
    const [tunnel] = policy.tunnels;
    const saved = convertToLocalNetworkAccess(stored, {
      ...policy,
      tunnels: [
        { ...tunnel, enabled: false, routedPrefixes: ['10.4.0.0/16'], endpointHost: 'other' },
      ],
    }).getHomeTunnelsList()[0];
    expect(saved.getEnabled()).toBe(false);
    expect(saved.getRoutedPrefixesList()).toEqual(['10.4.0.0/16']);
    expect(saved.getPeerPublicKey_asU8()).toEqual(publicKey);
    expect(saved.getSecretRef()).toBe(secretRef);
    expect(saved.getEndpointHost()).toBe('home.example');
    // The stored settings themselves are what the change is compared with.
    expect(stored.getHomeTunnelsList()[0].getEnabled()).toBe(true);
  });

  it('should write back everything it read', () => {
    const stored = storedPolicy();
    const saved = convertToLocalNetworkAccess(stored, read(stored));
    // Only the daemon says what it supports.
    saved.setSupportsSplitDnsPathModes(true);
    expect(saved.serializeBinary()).toEqual(stored.serializeBinary());
  });

  it('should refuse a tunnel that is not stored', () => {
    const stored = storedPolicy();
    const policy = read(stored);
    const tunnels = [{ ...policy.tunnels[0], id: ruleId }];
    expect(() => convertToLocalNetworkAccess(stored, { ...policy, tunnels })).toThrow();
  });
});

describe('Compare and set', () => {
  it('should compare with the exact stored settings', () => {
    const store = new PolicyStore();
    store.remember(storedSettings(storedPolicy()));
    const policy = read(storedPolicy());
    const update = store.update({ ...policy, enabled: false })!;
    expect(update.getPolicy()!.getEnabled()).toBe(false);
    expect(update.getExpected()!.serializeBinary()).toEqual(storedPolicy().serializeBinary());
  });

  it('should refuse a change to settings that are no longer stored', () => {
    const store = new PolicyStore();
    const policy = read(storedPolicy());
    expect(store.update(policy)).toBeUndefined();

    const changed = storedPolicy();
    changed.getHomeTunnelsList()[0].setSecretRef(ruleId);
    store.remember(storedSettings(changed));
    expect(store.update(policy)).toBeUndefined();
    expect(store.expected(policy.snapshot)).toBeUndefined();

    // Other settings can change without a conflict here.
    const settings = storedSettings(storedPolicy());
    settings.setAllowLan(true);
    store.remember(settings);
    expect(store.update(policy)).toBeDefined();
  });

  it('should work when nothing was ever stored', () => {
    const store = new PolicyStore();
    store.remember(storedSettings());
    const policy = read(new grpcTypes.LocalNetworkAccess());
    expect(
      store
        .update({ ...policy, enabled: true })
        ?.getPolicy()
        ?.getEnabled(),
    ).toBe(true);
  });
});

describe('WireGuard status', () => {
  const status = (change: (status: grpcTypes.HomeTunnelStatus) => unknown, revision = 1) => {
    const status = new grpcTypes.HomeTunnelStatus();
    status.setRevision(revision);
    change(status);
    return status;
  };
  const { Error: StatusError } = grpcTypes.HomeTunnelStatus;

  it('should read every state', () => {
    const state = (change: (status: grpcTypes.HomeTunnelStatus) => unknown) =>
      convertFromWireGuardStatus(status(change))?.state;
    expect(state((status) => status.setInactive(new Empty()))).toEqual({ type: 'inactive' });
    expect(state((status) => status.setConnecting(new Empty()))).toEqual({ type: 'connecting' });
    expect(state((status) => status.setWaitingForNetwork(new Empty()))).toEqual({
      type: 'waiting-for-network',
    });
    expect(state((status) => status.setLastHandshakeUnixSeconds(123))).toEqual({
      type: 'connected',
      lastHandshake: 123_000,
    });
    expect(state((status) => status.setError(StatusError.CREDENTIALS_UNAVAILABLE))).toEqual({
      type: 'keys-unavailable',
    });
    expect(state((status) => status.setError(StatusError.CARRIER_FAILED))).toEqual({
      type: 'failed',
    });
    expect(state((status) => status.setError(StatusError.WAITING_FOR_MULLVAD))).toEqual({
      type: 'waiting-for-mullvad',
    });
  });

  it('should read what keeps the tunnel from connecting', () => {
    const problem = (value: number) =>
      convertFromWireGuardStatus(
        status((status) => {
          status.setConnecting(new Empty());
          status.setProblem(value as grpcTypes.HomeTunnelStatus.Problem);
        }),
      )?.problem;
    expect(problem(grpcTypes.HomeTunnelStatus.Problem.NO_PROBLEM)).toBeUndefined();
    expect(problem(grpcTypes.HomeTunnelStatus.Problem.KEYS_UNREADABLE)).toBe('keys-unreadable');
    expect(problem(grpcTypes.HomeTunnelStatus.Problem.MULLVAD_NOT_CONNECTED)).toBe(
      'mullvad-not-connected',
    );
    expect(problem(99)).toBeUndefined();
  });

  it('should name a part of the group that pauses it', () => {
    const { Network } = grpcTypes.HomeConditionGroup;
    const pausedBy = (network: number, ssidHex?: string, cidr?: string) =>
      convertFromWireGuardStatus(
        status((status) => {
          const group = new grpcTypes.HomeConditionGroup();
          group.setNetwork(network as ReturnType<typeof group.getNetwork>);
          if (ssidHex !== undefined) {
            group.setSsidHex(ssidHex);
          }
          if (cidr !== undefined) {
            group.setCidr(cidr);
          }
          const pause = new grpcTypes.HomeConditionPause();
          pause.setMatchingGroup(group);
          status.setPausedByCondition(pause);
        }),
      )?.state;
    const paused = (reason: object) => ({ type: 'paused', reason });
    const range = '10.4.0.0/16';
    expect(pausedBy(Network.WIFI, '616c70696e65', range)).toEqual(
      paused({ type: 'wifi', wifiName: '616c70696e65' }),
    );
    expect(pausedBy(Network.ETHERNET, undefined, range)).toEqual(
      paused({ type: 'range', cidr: range }),
    );
    expect(pausedBy(Network.ANY_WIFI)).toEqual(paused({ type: 'this-kind' }));
    expect(pausedBy(Network.ETHERNET, undefined, 'home')).toBeUndefined();
  });

  it('should read why it is paused and on which network', () => {
    const paused = status((status) => {
      const pause = new grpcTypes.HomeConditionPause();
      pause.setMatchingCidr('10.4.200.0/26');
      status.setPausedByCondition(pause);
      const network = new grpcTypes.HomeConditionNetwork();
      network.setTransport(grpcTypes.HomeConditionNetwork.Transport.WIFI);
      network.setSsidHex(burrow);
      network.setAddressesList(['10.4.200.42/26']);
      status.setNetwork(network);
    });
    expect(convertFromWireGuardStatus(paused)).toEqual({
      revision: 1,
      state: { type: 'paused', reason: { type: 'range', cidr: '10.4.200.0/26' } },
      network: { transport: 'wifi', wifiName: burrow, addresses: ['10.4.200.42/26'] },
    });
    paused.getNetwork()!.setSsidHex('xyz');
    expect(convertFromWireGuardStatus(paused)).toBeUndefined();
  });

  it('should ignore a status that says nothing usable', () => {
    const connected = (status: grpcTypes.HomeTunnelStatus) =>
      status.setLastHandshakeUnixSeconds(123);
    expect(convertFromWireGuardStatus(status(() => undefined))).toBeUndefined();
    expect(convertFromWireGuardStatus(status(connected, 0))).toBeUndefined();
    for (const seconds of [0, -1, Number.MAX_SAFE_INTEGER]) {
      const invalid = status((status) => status.setLastHandshakeUnixSeconds(seconds));
      expect(convertFromWireGuardStatus(invalid)).toBeUndefined();
    }
    const unspecified = status((status) => status.setError(StatusError.UNSPECIFIED));
    expect(convertFromWireGuardStatus(unspecified)).toBeUndefined();
  });
});

describe('Local network status', () => {
  it('should read the messages that the daemon and Android are tested with', () => {
    const fixture = path.resolve(
      import.meta.dirname,
      '../../../../../../mullvad-management-interface/testdata/local-network-status.hex',
    );
    const statuses = fs
      .readFileSync(fixture, 'utf8')
      .trim()
      .split(/\s+/)
      .map((line) => grpcTypes.LocalNetworkStatus.deserializeBinary(Buffer.from(line, 'hex')))
      .map(convertFromLocalNetworkStatus);
    expect(statuses.map(({ connectedWifi }) => connectedWifi)).toEqual([
      { type: 'known', wifiName: '00ff4120' },
      ...['permission-missing', 'location-off', 'not-on-wifi', 'multiple-wifi', 'pending'].map(
        (reason) => ({ type: 'unknown', reason }),
      ),
    ]);
    for (const status of statuses) {
      expect(status.observerAvailable).toBe(true);
      expect(status.forwarding).toBe('not-available');
      expect(
        status.rules.map(({ state }) => ('reason' in state ? state.reason : state.type)),
      ).toEqual([
        'conditions-met',
        'policy-off',
        'rule-off',
        'local-permission-missing',
        'location-permission-missing',
        'background-location-missing',
        'location-off',
        'no-eligible-network',
        'waiting-for-network-details',
        'different-wifi',
        'wifi-name-unknown',
        'multiple-networks',
        'observer-unavailable',
      ]);
    }
  });

  it('should read what holds the ranges, split DNS and the local networks', () => {
    const { UnprotectedReason, SplitDnsState, LocalGuard } = grpcTypes.LocalNetworkStatus;
    const wifi = new grpcTypes.ConnectedWifi();
    wifi.setUnknown(grpcTypes.ConnectedWifi.UnknownReason.NOT_ON_WIFI);
    const status = new grpcTypes.LocalNetworkStatus();
    status.setCurrentWifi(wifi);
    const read = () => {
      const sent = grpcTypes.LocalNetworkStatus.deserializeBinary(status.serializeBinary());
      const { unprotected, splitDns, localGuard } = convertFromLocalNetworkStatus(sent);
      return [unprotected, splitDns, localGuard];
    };
    expect(read()).toEqual([undefined, undefined, undefined]);
    status.setUnprotected(UnprotectedReason.INTERRUPTED);
    status.setSplitDns(SplitDnsState.SPLIT_DNS_PORT_IN_USE);
    status.setLocalGuard(LocalGuard.LOCAL_GUARD_SEVERAL_CABLES);
    expect(read()).toEqual(['interrupted', 'port-in-use', 'several-cables']);
    status.setUnprotected(UnprotectedReason.VPN_PERMISSION_MISSING);
    status.setSplitDns(SplitDnsState.SPLIT_DNS_FAILED);
    status.setLocalGuard(LocalGuard.LOCAL_GUARD_CLOSED);
    expect(read()).toEqual(['vpn-permission-missing', 'failed', 'closed']);
    status.setUnprotected(99 as grpcTypes.LocalNetworkStatus.UnprotectedReason);
    expect(read()[0]).toBe('interrupted');
  });

  it('should read why DNS servers are blocked', () => {
    const { Reason } = grpcTypes.BlockedDnsServer;
    const wifi = new grpcTypes.ConnectedWifi();
    wifi.setUnknown(grpcTypes.ConnectedWifi.UnknownReason.NOT_ON_WIFI);
    const status = new grpcTypes.LocalNetworkStatus();
    status.setCurrentWifi(wifi);
    for (const reason of [Reason.SAME_DOMAIN, Reason.ONE_LABEL, Reason.EARLIER_LOOKUPS]) {
      const server = new grpcTypes.BlockedDnsServer();
      server.setAddress('192.0.2.1:853');
      server.setReason(reason);
      server.setDomain('nas');
      status.addBlockedDns(server);
    }
    const sent = grpcTypes.LocalNetworkStatus.deserializeBinary(status.serializeBinary());
    expect(convertFromLocalNetworkStatus(sent).blockedDns).toEqual([
      { type: 'same-domain', domain: 'nas' },
      { type: 'one-label', entry: 'nas' },
      { type: 'earlier-lookups' },
    ]);
  });

  it('should keep the revision of a status that it does not understand', () => {
    const status = new grpcTypes.LocalNetworkStatus();
    status.setRevision(7);
    status.setObserverAvailable(true);
    expect(convertFromLocalNetworkStatus(status)).toEqual({
      revision: 7,
      observerAvailable: false,
      forwarding: 'unknown',
      connectedWifi: { type: 'unknown', reason: 'pending' },
      rules: [],
    });
  });
});

describe('Imports', () => {
  it('should send every field of the form', () => {
    const input = {
      privateKey: 'private',
      addresses: 'addresses',
      dns: 'dns',
      mtu: 'mtu',
      publicKey: 'public',
      presharedKey: 'preshared',
      allowedIps: 'allowed',
      endpoint: 'endpoint',
      keepalive: 'keepalive',
    };
    expect(convertToManualImport(input).getManual()?.toObject()).toEqual(input);
  });

  it('should tell unchanged ranges from no ranges', () => {
    const unchanged = convertToImportConfirmation({ draftId: 'draft' });
    expect(unchanged.getDraft()?.getId()).toBe('draft');
    expect(unchanged.hasRoutes()).toBe(false);
    expect(unchanged.hasSplitDns()).toBe(false);
    const none = convertToImportConfirmation({ draftId: 'draft', routedPrefixes: [] });
    expect(none.hasRoutes()).toBe(true);
  });

  it('should leave the ID of the new tunnel to the daemon', () => {
    const splitDns = convertToImportConfirmation({
      draftId: 'draft',
      splitDns: { enabled: true, suffixes: ['home.'], tunnel: {}, path: 'tunnel' },
    }).getSplitDns()!;
    expect(splitDns.hasHomeTunnel()).toBe(true);
    expect(splitDns.getHomeTunnel()!.hasProfileId()).toBe(false);
  });

  it('should read a preview', () => {
    const preview = new grpcTypes.HomeImportPreview();
    const draft = new grpcTypes.HomeImportDraft();
    draft.setId('draft');
    preview.setDraft(draft);
    preview.setEndpointHost('vpn.example.net');
    preview.setMtu(1380);
    expect(convertFromImportPreview(preview)).toMatchObject({
      draftId: 'draft',
      endpointHost: 'vpn.example.net',
      mtu: 1380,
      persistentKeepalive: undefined,
      amneziaWg: false,
    });
    preview.setAmneziaWg(true);
    expect(convertFromImportPreview(preview).amneziaWg).toBe(true);
  });
});

describe('AmneziaWG', () => {
  it('should keep the settings of a tunnel without showing them', () => {
    const amnezia = new grpcTypes.HomeAmnezia();
    amnezia.setParameters('Jc = 4');
    amnezia.setHeaderProtection(true);
    const tunnel = storedTunnel();
    tunnel.setAmnezia(amnezia);
    const stored = new grpcTypes.LocalNetworkAccess();
    stored.setHomeTunnelsList([tunnel]);

    const policy = convertFromLocalNetworkAccess(stored) as LocalNetworkAccess;
    expect(policy.tunnels[0].amneziaWg).toBe(true);
    expect(JSON.stringify(policy)).not.toContain('Jc');
    const tunnels = [{ ...policy.tunnels[0], enabled: false }];
    const [saved] = convertToLocalNetworkAccess(stored, {
      ...policy,
      tunnels,
    }).getHomeTunnelsList();
    expect(saved.getEnabled()).toBe(false);
    expect(saved.getAmnezia()!.toObject()).toEqual(amnezia.toObject());
  });
});

describe('Refused imports', () => {
  const { Reason } = grpcTypes.HomeImportRefusal;
  const { Fault } = grpcTypes.HomeImportRefusal;
  const readRefusal = (
    reason: grpcTypes.HomeImportRefusal.Reason,
    field = '',
    fault: grpcTypes.HomeImportRefusal.Fault = Fault.WRONG,
  ) => {
    const refusal = new grpcTypes.HomeImportRefusal();
    refusal.setReason(reason);
    refusal.setField(field);
    refusal.setFault(fault);
    const result = new grpcTypes.HomeImportResult();
    result.setRefusal(refusal);
    try {
      return convertFromImportResult(result);
    } catch (error) {
      return convertToImportError(error);
    }
  };

  it('should have a text of its own for every reason', () => {
    const texts = Object.values(Reason).map((reason) => {
      const error = readRefusal(reason as grpcTypes.HomeImportRefusal.Reason, 'Jmin/Jmax');
      return importErrorText(error as ImportError);
    });
    expect(texts).toHaveLength(10);
    expect(new Set(texts).size).toBe(texts.length);
    expect(texts[Reason.INVALID_FIELD]).toBe('Jmin/Jmax has a wrong value.');
  });

  it('should say what is wrong with a setting', () => {
    const text = (fault: grpcTypes.HomeImportRefusal.Fault) =>
      importErrorText(readRefusal(Reason.INVALID_FIELD, 'MTU', fault) as ImportError);
    expect(text(Fault.MISSING)).toBe('MTU is missing.');
    expect(text(Fault.TWICE)).toBe('MTU is there twice.');
    expect(text(99 as grpcTypes.HomeImportRefusal.Fault)).toBe('MTU has a wrong value.');
  });

  it('should not promise a name or a reason that it does not have', () => {
    expect(readRefusal(Reason.INVALID_FIELD)).toBe('invalid-input');
    expect(readRefusal(99 as grpcTypes.HomeImportRefusal.Reason)).toBe('invalid-input');
  });
});

describe('Tools', () => {
  it('should read a route', () => {
    const route = new grpcTypes.ToolRouteInfo();
    route.setKind(grpcTypes.ToolRouteInfo.Kind.WIREGUARD_TUNNEL);
    route.setRange('10.4.200.0/24');
    route.setCaptureEpoch(77);
    route.setNetworkHandle(89);
    expect(convertFromToolRoute(route)).toMatchObject({
      kind: 'wireguard',
      blockReason: 'unspecified',
      range: '10.4.200.0/24',
      interfaceName: undefined,
      captureEpoch: 77,
      networkHandle: 89,
    });
    expect(convertFromToolRoute(undefined).kind).toBe('unknown');
  });

  it('should keep the name of every reason to block', () => {
    for (const [name, reason] of Object.entries(grpcTypes.ToolRouteInfo.BlockReason)) {
      const route = new grpcTypes.ToolRouteInfo();
      route.setBlockReason(reason as grpcTypes.ToolRouteInfo.BlockReason);
      const expected = name.replace('BLOCK_REASON_', '').toLowerCase().replaceAll('_', '-');
      expect(convertFromToolRoute(route).blockReason).toBe(expected);
    }
  });

  it('should never name a server for a question that was not sent', () => {
    const route = new grpcTypes.ToolRouteInfo();
    route.setKind(grpcTypes.ToolRouteInfo.Kind.BLOCKED);
    route.setBlockReason(grpcTypes.ToolRouteInfo.BlockReason.SPLIT_DNS_UNAVAILABLE);
    const answer = new grpcTypes.DnsCheckAnswer();
    answer.setOutcome(grpcTypes.DnsCheckAnswer.Outcome.BLOCKED);
    answer.setResponseCode(2);
    answer.setServer('10.4.200.53');
    answer.setRoute(route);
    expect(convertFromDnsCheckAnswer(answer)).toMatchObject({
      outcome: 'blocked',
      responseCode: 2,
      server: undefined,
      route: { kind: 'blocked', blockReason: 'split-dns-unavailable' },
    });
  });
});

describe('Errors', () => {
  const error = (code: grpc.status) => Object.assign(new Error('PrivateKey = canary'), { code });
  const { status } = grpc;

  it('should name what went wrong without repeating the message', () => {
    expect(convertToPolicyChangeError(error(status.ABORTED))).toBe('conflict');
    expect(convertToPolicyChangeError(error(status.INVALID_ARGUMENT))).toBe('invalid');
    expect(convertToPolicyChangeError(error(status.INTERNAL))).toBe('failed');
    expect(convertToDeleteTunnelError(error(status.ABORTED))).toBe('conflict');
    expect(convertToDeleteTunnelError(error(status.FAILED_PRECONDITION))).toBe(
      'in-use-by-split-dns',
    );
    expect(convertToDeleteTunnelError(error(status.UNAVAILABLE))).toBe('failed');
    expect(convertToImportError(error(status.INVALID_ARGUMENT))).toBe('invalid-input');
    expect(convertToImportError(error(status.FAILED_PRECONDITION))).toBe('preview-expired');
    expect(convertToImportError(error(status.ABORTED))).toBe('policy-changed');
    expect(convertToImportError(error(status.UNAVAILABLE))).toBe('unavailable');
    expect(convertToImportError(new Error('no code'))).toBe('unexpected');
    expect(convertToToolError(error(status.UNAVAILABLE))).toBe('failed');
  });

  it('should read why nothing was saved', () => {
    const refused = (details: string, code = status.INTERNAL) => {
      const metadata = new grpc.Metadata();
      metadata.set('grpc-status-details-bin', Buffer.from(details));
      return Object.assign(new Error(), { code, metadata });
    };
    for (const [details, problem] of [
      ['not_saved_disk_full', 'disk-full'],
      ['not_saved_disk_not_writable', 'disk-not-writable'],
      ['range_used_twice', 'range-used-twice'],
    ]) {
      expect(convertToPolicyChangeError(refused(details))).toBe(problem);
      expect(convertToDeleteTunnelError(refused(details))).toBe(problem);
      expect(convertToImportError(refused(details))).toBe(problem);
    }
    // One that only a newer daemon knows.
    expect(convertToPolicyChangeError(refused('else', status.ABORTED))).toBe('conflict');
  });

  it('should treat a call that the daemon does not know as unsupported', () => {
    const unknown = error(status.UNIMPLEMENTED);
    expect(convertToPolicyChangeError(unknown)).toBe('unsupported');
    expect(convertToDeleteTunnelError(unknown)).toBe('unsupported');
    expect(convertToImportError(unknown)).toBe('unsupported');
    expect(convertToToolError(unknown)).toBe('unsupported');
    expect(convertToSupport(unknown)).toBe('unsupported');
    expect(convertToSupport(error(status.INVALID_ARGUMENT))).toBe('supported');
    expect(convertToSupport(error(status.UNAVAILABLE))).toBe('unknown');
  });
});
