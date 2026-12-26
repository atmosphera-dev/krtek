import { describe, expect, it } from 'vitest';

import {
  getHostnameText,
  getInAddress,
  getInternetLocation,
  getSelectedLocationName,
} from '../../../src/renderer/features/home/utils';
import {
  ITunnelEndpoint,
  Ownership,
  RelayLocation,
  TunnelState,
} from '../../../src/shared/daemon-rpc-types';

const endpoint: ITunnelEndpoint = {
  address: '203.0.113.14:51820',
  protocol: 'udp',
  quantumResistant: false,
  daita: false,
};

const connected = (tunnelEndpoint: ITunnelEndpoint): TunnelState => ({
  state: 'connected',
  details: { endpoint: tunnelEndpoint },
});

describe('Connection details', () => {
  it('should show the address of the server', () => {
    expect(getInAddress(connected(endpoint))).toBe('203.0.113.14:51820 UDP');
  });

  it('should show the first address that traffic goes to', () => {
    const multihop: ITunnelEndpoint = {
      ...endpoint,
      entryEndpoint: { address: '203.0.113.20:53', transportProtocol: 'udp' },
    };
    const obfuscated: ITunnelEndpoint = {
      ...multihop,
      obfuscationEndpoint: {
        address: '203.0.113.30:443',
        protocol: 'tcp',
        obfuscationType: 'udp2tcp',
      },
    };

    expect(getInAddress(connected(multihop))).toBe('203.0.113.20:53 UDP');
    expect(getInAddress(connected(obfuscated))).toBe('203.0.113.30:443 TCP');
  });

  it('should have no address without a connection', () => {
    expect(getInAddress({ state: 'disconnected', lockedDown: false })).toBeUndefined();
    expect(getInAddress({ state: 'connecting' })).toBeUndefined();
  });

  it('should name both servers of a multihop connection', () => {
    expect(getHostnameText('ca-van-wg-202')).toBe('ca-van-wg-202');
    expect(getHostnameText('ca-van-wg-202', 'se-got-wg-001')).toBe(
      'ca-van-wg-202 via se-got-wg-001',
    );
    expect(getHostnameText()).toBeUndefined();
  });
});

describe('Location', () => {
  it('should join what is known about where the internet sees the computer', () => {
    expect(getInternetLocation('Canada', 'Vancouver')).toBe('Canada, Vancouver');
    expect(getInternetLocation('Canada')).toBe('Canada');
    expect(getInternetLocation(undefined, undefined)).toBe('');
  });

  it('should name the selected location', () => {
    const customLists = [{ id: 'list', name: 'My list', locations: [] }];
    const countries = [
      {
        name: 'Canada',
        code: 'ca',
        cities: [{ name: 'Vancouver', code: 'van', latitude: 0, longitude: 0, relays: [] }],
      },
    ];
    const getName = (location: 'any' | RelayLocation) =>
      getSelectedLocationName(
        {
          normal: {
            location,
            providers: [],
            ownership: Ownership.any,
            wireguard: { ipVersion: 'any', multihop: 'never', entryLocation: 'any' },
          },
        },
        customLists,
        countries,
      );

    expect(getName('any')).toBe('Automatic');
    expect(getName({ customList: 'list' })).toBe('My list');
    expect(getName({ customList: 'gone' })).toBe('Unknown');
    expect(getName({ country: 'ca' })).toBe('Canada');
    expect(getName({ country: 'xx' })).toBe('Unknown');
    expect(getName({ country: 'ca', city: 'van' })).toBe('Vancouver');
    expect(getName({ country: 'ca', city: 'xxx' })).toBe('Unknown');
    expect(getName({ country: 'ca', city: 'van', hostname: 'ca-van-wg-202' })).toBe(
      'Vancouver (ca-van-wg-202)',
    );
  });
});
