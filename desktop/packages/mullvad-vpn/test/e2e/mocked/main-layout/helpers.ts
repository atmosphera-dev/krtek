import { ElectronApplication, Page } from 'playwright';

import {
  ErrorStateCause,
  FeatureIndicator,
  FirewallPolicyErrorType,
  ILocation,
  ITunnelEndpoint,
  TunnelParameterError,
  TunnelState,
} from '../../../../src/shared/daemon-rpc-types';
import {
  LocalNetworkAccess,
  WireGuardState,
  WireGuardTunnel,
} from '../../../../src/shared/private-networks/types';
import { wifiNameFromText } from '../../../../src/shared/private-networks/wifi-name';
import { Size } from '../../../../src/shared/window-size';
import { MockedTestUtils } from '../mocked-utils';

export type Account = 'logged-out' | 'logged-in' | 'out-of-time' | 'removed';

export interface WireGuardSetup {
  tunnel?: Pick<WireGuardTunnel, 'enabled' | 'routedPrefixes'>;
  state?: WireGuardState;
}

export interface MainState {
  name: string;
  account: Account;
  tunnel: TunnelState;
  wireGuard: WireGuardSetup;
  lockdownMode?: boolean;
  unprotected?: boolean;
  headline: string;
  subtitle: string;
  mascot: string;
  // Has a button that lets traffic through again.
  unblocks?: boolean;
}

const here: ILocation = {
  country: 'United States',
  city: 'Portland',
  latitude: 45,
  longitude: -122,
  mullvadExitIp: false,
};

const vancouver: ILocation = {
  country: 'Canada',
  city: 'Vancouver',
  latitude: 49,
  longitude: -123,
  mullvadExitIp: true,
  hostname: 'ca-van-wg-202',
  ipv4: '198.51.100.16',
  ipv6: '2001:db8:70a:1::e031',
};

const endpoint: ITunnelEndpoint = {
  address: '203.0.113.14:51820',
  protocol: 'udp',
  quantumResistant: true,
  daita: false,
};

const disconnected: TunnelState = { state: 'disconnected', location: here, lockedDown: false };
const live = {
  details: { endpoint, location: vancouver },
  featureIndicators: [FeatureIndicator.quantumResistance],
};
const connecting: TunnelState = { state: 'connecting', ...live };
const connected: TunnelState = { state: 'connected', ...live };

const routedPrefixes = ['192.168.0.0/16'];
const wireGuardOff: WireGuardSetup = { tunnel: { enabled: false, routedPrefixes } };
const wireGuardOn: WireGuardSetup = {
  tunnel: { enabled: true, routedPrefixes },
  state: { type: 'connected', lastHandshake: Date.now() },
};
const pausedOn = (name: string): WireGuardState => ({
  type: 'paused',
  reason: { type: 'wifi', wifiName: wifiNameFromText(name)! },
});

const savedTunnel: WireGuardTunnel = {
  id: '00000000-0000-0000-0000-000000000001',
  importId: 'first-import',
  enabled: false,
  routeThroughMullvad: false,
  routedPrefixes,
  conditions: { enabled: false, mode: 'pause-on-match', wifiNames: [], cidrs: [] },
  peerAllowedIps: ['0.0.0.0/0'],
  addresses: ['10.8.0.2/32'],
  endpointHost: 'vpn.example.net',
  endpointPort: 51820,
  dnsServers: [],
  amneziaWg: false,
};

// The ten states of mock 1s, in the same order.
export const stripStates: MainState[] = [
  {
    name: 'first start',
    account: 'logged-out',
    tunnel: disconnected,
    wireGuard: {},
    headline: 'Disconnected',
    subtitle: 'United States, Portland',
    mascot: 'disconnected',
  },
  {
    name: 'only WireGuard',
    account: 'logged-out',
    tunnel: disconnected,
    wireGuard: wireGuardOn,
    headline: 'Connected',
    subtitle: 'WireGuard',
    mascot: 'wireGuard',
  },
  {
    name: 'logged in, both off',
    account: 'logged-in',
    tunnel: disconnected,
    wireGuard: wireGuardOff,
    headline: 'Disconnected',
    subtitle: 'United States, Portland',
    mascot: 'disconnected',
  },
  {
    name: 'connecting',
    account: 'logged-in',
    tunnel: connecting,
    wireGuard: wireGuardOff,
    headline: 'Connecting...',
    subtitle: 'Mullvad',
    mascot: 'mullvad',
  },
  {
    name: 'both on',
    account: 'logged-in',
    tunnel: connected,
    wireGuard: wireGuardOn,
    headline: 'Connected',
    subtitle: 'Mullvad + WireGuard',
    mascot: 'both',
  },
  {
    name: 'paused',
    account: 'logged-in',
    tunnel: disconnected,
    wireGuard: {
      tunnel: { enabled: true, routedPrefixes },
      state: pausedOn('Burrow'),
    },
    headline: 'Paused',
    subtitle: 'WireGuard',
    mascot: 'disconnected',
  },
  {
    name: 'blocked',
    account: 'logged-in',
    tunnel: {
      state: 'error',
      details: {
        cause: ErrorStateCause.tunnelParameterError,
        parameterError: TunnelParameterError.noMatchingRelay,
      },
    },
    wireGuard: wireGuardOn,
    headline: 'Blocked',
    subtitle: 'Mullvad',
    mascot: 'frozenWireGuard',
  },
  {
    name: 'WireGuard failed',
    account: 'logged-in',
    tunnel: disconnected,
    wireGuard: { tunnel: { enabled: true, routedPrefixes }, state: { type: 'failed' } },
    headline: 'Disconnected',
    subtitle: 'United States, Portland',
    mascot: 'wireGuardError',
  },
  {
    name: 'out of time',
    account: 'out-of-time',
    tunnel: disconnected,
    wireGuard: wireGuardOn,
    headline: 'Connected',
    subtitle: 'WireGuard',
    mascot: 'wireGuard',
  },
  {
    name: 'device removed',
    account: 'removed',
    tunnel: disconnected,
    wireGuard: wireGuardOn,
    headline: 'Connected',
    subtitle: 'WireGuard',
    mascot: 'wireGuard',
  },
];

// States that are not drawn in the strip, with the notices that take the most space.
export const otherStates: MainState[] = [
  {
    name: 'device removed while blocking',
    account: 'removed',
    tunnel: { state: 'disconnecting', details: 'block' },
    wireGuard: {},
    headline: 'Blocking...',
    subtitle: '',
    mascot: 'frozen',
  },
  {
    name: 'lockdown mode',
    account: 'logged-in',
    tunnel: { ...disconnected, lockedDown: true },
    wireGuard: wireGuardOff,
    headline: 'Disconnected',
    subtitle: 'United States, Portland',
    mascot: 'disconnected',
  },
  {
    name: 'lockdown mode without an account',
    account: 'logged-out',
    tunnel: { ...disconnected, lockedDown: true },
    wireGuard: wireGuardOff,
    headline: 'Disconnected',
    subtitle: 'United States, Portland',
    mascot: 'disconnected',
    unblocks: true,
  },
  {
    name: 'blocked without an account',
    account: 'logged-out',
    tunnel: { state: 'error', details: { cause: ErrorStateCause.isOffline } },
    wireGuard: wireGuardOff,
    headline: 'Blocked',
    subtitle: 'Mullvad',
    mascot: 'frozen',
    unblocks: true,
  },
  {
    name: 'lockdown mode with only WireGuard and without an account',
    account: 'logged-out',
    tunnel: { ...disconnected, lockedDown: true },
    wireGuard: wireGuardOn,
    lockdownMode: true,
    headline: 'Connected',
    subtitle: 'WireGuard',
    mascot: 'wireGuard',
    unblocks: true,
  },
  {
    name: 'traffic might be leaking',
    account: 'logged-in',
    tunnel: {
      state: 'error',
      details: {
        cause: ErrorStateCause.setFirewallPolicyError,
        policyError: { type: FirewallPolicyErrorType.generic },
        blockingError: { type: FirewallPolicyErrorType.generic },
      },
    },
    wireGuard: wireGuardOff,
    headline: 'FAILED TO CONNECT',
    subtitle: 'United States, Portland',
    mascot: 'frozen',
  },
  {
    name: 'ranges not protected',
    account: 'logged-in',
    tunnel: disconnected,
    wireGuard: wireGuardOn,
    unprotected: true,
    headline: 'Not protected',
    subtitle: 'United States, Portland',
    mascot: 'disconnected',
  },
  {
    name: 'ranges not protected in lockdown mode without an account',
    account: 'logged-out',
    tunnel: { ...disconnected, lockedDown: true },
    wireGuard: wireGuardOff,
    unprotected: true,
    headline: 'Not protected',
    subtitle: 'United States, Portland',
    mascot: 'disconnected',
    unblocks: true,
  },
  {
    name: 'waiting for network',
    account: 'logged-in',
    tunnel: disconnected,
    wireGuard: {
      tunnel: { enabled: true, routedPrefixes },
      state: { type: 'waiting-for-network' },
    },
    headline: 'Waiting for network',
    subtitle: 'WireGuard',
    mascot: 'disconnected',
  },
  {
    name: 'both connecting',
    account: 'logged-in',
    tunnel: connecting,
    wireGuard: { tunnel: { enabled: true, routedPrefixes }, state: { type: 'connecting' } },
    headline: 'Connecting...',
    subtitle: 'Mullvad + WireGuard',
    mascot: 'both',
  },
];

export const longNames = {
  deviceName: 'exceptionally verbose underground tunneling mole',
  state: {
    name: 'long names',
    account: 'logged-in',
    tunnel: {
      state: 'connected',
      details: {
        endpoint,
        location: {
          ...vancouver,
          country: 'The United Kingdom of Great Britain and Northern Ireland',
          city: 'Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch',
          hostname: 'gb-llanfairpwllgwyngyll-wg-socks5-202',
          entryHostname: 'gb-llanfairpwllgwyngyll-wg-socks5-101',
        },
      },
      featureIndicators: [
        FeatureIndicator.daita,
        FeatureIndicator.quantumResistance,
        FeatureIndicator.multihop,
        FeatureIndicator.udp2tcp,
        FeatureIndicator.lanSharing,
      ],
    },
    wireGuard: {
      tunnel: {
        enabled: true,
        routedPrefixes: ['192.168.0.0/16', '10.0.0.0/8', '172.16.0.0/12', 'fd00:1234:5678::/48'],
      },
      // The longest that a name can be.
      state: pausedOn('WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW'),
    },
    headline: 'Connected',
    subtitle: 'Mullvad',
    mascot: 'mullvad',
  } satisfies MainState,
};

export interface Position {
  x: number;
  y: number;
  width?: number;
  height: number;
}

export type Layout = Record<string, Position>;

export const createHelpers = (app: ElectronApplication, page: Page, util: MockedTestUtils) => {
  const setAccount = async (account: Account, deviceName = 'ideal bongo') => {
    const day = 24 * 60 * 60 * 1000;

    switch (account) {
      case 'logged-out':
        await util.ipc.account.device.notify({
          type: 'logged out',
          deviceState: { type: 'logged out' },
        });
        break;
      case 'removed':
        await util.ipc.account.device.notify({ type: 'revoked', deviceState: { type: 'revoked' } });
        break;
      case 'logged-in':
      case 'out-of-time':
        await util.ipc.account.device.notify({
          type: 'logged in',
          deviceState: {
            type: 'logged in',
            accountAndDevice: {
              accountNumber: '1234123412341234',
              device: { id: '1', name: deviceName, created: new Date(0) },
            },
          },
        });
        await util.ipc.account[''].notify({
          expiry: new Date(
            Date.now() + (account === 'logged-in' ? 289.5 * day : -day),
          ).toISOString(),
        });
        break;
    }
  };

  const setState = async (state: MainState, deviceName?: string) => {
    await setAccount(state.account, deviceName);
    await util.ipc.tunnel[''].notify(state.tunnel);
    await setWireGuard(state.wireGuard, state.lockdownMode, state.unprotected);
  };

  // Sends what the daemon would send. It keeps the snapshot, so that the fake daemon accepts changes.
  const setWireGuard = async (
    { tunnel, state = { type: 'inactive' } }: WireGuardSetup,
    lockdownMode = false,
    unprotected = false,
  ) => {
    const { settings, privateNetworks } = await page.evaluate(() => window.ipc.state.get());
    const policy = settings.localNetworkAccess as LocalNetworkAccess;
    await util.ipc.settings[''].notify({
      ...settings,
      lockdownMode,
      localNetworkAccess: { ...policy, tunnels: tunnel ? [{ ...savedTunnel, ...tunnel }] : [] },
    });
    await util.ipc.privateNetworks[''].notify({
      ...privateNetworks!,
      wireGuardStatus: { ...privateNetworks!.wireGuardStatus!, state },
      localNetworkStatus: {
        ...privateNetworks!.localNetworkStatus!,
        unprotected: unprotected ? 'interrupted' : undefined,
      },
    });
  };

  // With reduced motion every change of a style is a transition of a millisecond, also of a font size.
  // It only gets on when a frame is drawn, which can take a while.
  const waitForTransitions = () =>
    page.evaluate(async () => {
      const transitions = document
        .getAnimations()
        .filter((animation) => animation instanceof CSSTransition);
      await Promise.allSettled(transitions.map(({ finished }) => finished));
    });

  const setWindowSize = async (size: Size) => {
    await app.evaluate(({ BrowserWindow }, { width, height }) => {
      BrowserWindow.getAllWindows()[0].setContentSize(width, height);
    }, size);
    await page.waitForFunction(
      ({ width, height }) => window.innerWidth === width && window.innerHeight === height,
      size,
    );
    await waitForTransitions();
  };

  // Where everything is that can be clicked or that the eye rests on. The account button is as wide
  // as its text, so of that only the corner that it grows from is compared.
  const measure = async (): Promise<Layout> =>
    page.evaluate(() => {
      const find = (testId: string) => document.querySelector(`[data-testid="${testId}"]`);
      const elements: Record<string, Element | null> = {
        mullvadRow: find('mullvad-switch'),
        mullvadSwitch:
          find('mullvad-switch')?.querySelector('[data-testid="switch-track"]') ?? null,
        locationRow: find('location-row') ?? find('login-row'),
        reconnectRow: find('reconnect-row'),
        activeFeaturesRow: find('active-features-row'),
        connectionDetailsRow: find('connection-details-row'),
        wireGuardRow: find('wireguard-switch'),
        wireGuardSwitch:
          find('wireguard-switch')?.querySelector('[data-testid="switch-track"]') ?? null,
        wireGuardSettingsRow: find('wireguard-row'),
        gear: find('settings-button'),
        account: find('account-button'),
        wordmark: find('wordmark'),
        back: find('back-button'),
        mascot: find('mascot'),
        noticeSlot: find('notice-slot'),
      };

      const layout: Record<string, { x: number; y: number; width?: number; height: number }> = {};
      for (const [name, element] of Object.entries(elements)) {
        if (element) {
          const { x, y, width, height } = element.getBoundingClientRect();
          layout[name] = name === 'account' ? { x, y, height } : { x, y, width, height };
        }
      }
      // These are centered texts, so only their line is compared.
      for (const name of ['headline', 'headline-subtitle']) {
        const element = find(name);
        if (element) {
          const { y, height } = element.getBoundingClientRect();
          layout[name] = { x: 0, y, height };
        }
      }
      return layout;
    });

  return { setAccount, setState, setWireGuard, setWindowSize, waitForTransitions, measure };
};

export type MainLayoutHelpers = ReturnType<typeof createHelpers>;
