import { Page } from 'playwright';

import type { IpcRendererEventChannel } from '../../../../src/renderer/lib/ipc-event-channel';
import { LocalNetworkAccess, WireGuardTunnel } from '../../../../src/shared/private-networks/types';

type RendererWindow = { ipc: typeof IpcRendererEventChannel };

export const tunnel: WireGuardTunnel = {
  id: '00000000-0000-0000-0000-00000000000a',
  importId: 'first-import',
  enabled: false,
  routeThroughMullvad: false,
  routedPrefixes: ['192.168.0.0/16'],
  conditions: { enabled: false, mode: 'pause-on-match', wifiNames: [], cidrs: [] },
  peerAllowedIps: ['192.168.0.0/16'],
  addresses: ['192.168.200.2/32'],
  endpointHost: 'vpn.example.net',
  endpointPort: 51820,
  dnsServers: [],
  amneziaWg: false,
};

export async function getSettings(page: Page) {
  return page.evaluate(() => {
    const { settings } = (window as unknown as RendererWindow).ipc.state.get();
    return { localNetworkAccess: settings.localNetworkAccess as LocalNetworkAccess };
  });
}

export async function setPolicy(page: Page, policy: LocalNetworkAccess) {
  await page.evaluate(
    (policy) => (window as unknown as RendererWindow).ipc.privateNetworks.setPolicy(policy),
    policy,
  );
}
