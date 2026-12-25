import { sprintf } from 'sprintf-js';

import {
  ITunnelEndpoint,
  parseSocketAddress,
  RelayProtocol,
  TunnelState,
} from '../../../../shared/daemon-rpc-types';
import { messages } from '../../../../shared/gettext';

// The address that this device talks to, for example "203.0.113.14:51820 UDP".
export function getInAddress(tunnelState: TunnelState): string | undefined {
  if (
    (tunnelState.state !== 'connected' && tunnelState.state !== 'connecting') ||
    tunnelState.details === undefined
  ) {
    return undefined;
  }

  const { address, protocol } = getFirstEndpoint(tunnelState.details.endpoint);
  const { host, port } = parseSocketAddress(address);
  return `${host}:${port} ${protocol.toUpperCase()}`;
}

export function getHostnameText(hostname?: string, entryHostname?: string): string | undefined {
  if (hostname && entryHostname) {
    return sprintf(
      // TRANSLATORS: The hostname line displayed below the country on the main screen
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(relay)s - the relay hostname
      // TRANSLATORS: %(entry)s - the entry relay hostname
      messages.pgettext('connection-info', '%(relay)s via %(entry)s'),
      { relay: hostname, entry: entryHostname },
    );
  }
  return hostname;
}

// Obfuscation comes before multihop, because it wraps the connection to the entry server.
function getFirstEndpoint(endpoint: ITunnelEndpoint): { address: string; protocol: RelayProtocol } {
  if (endpoint.obfuscationEndpoint) {
    return endpoint.obfuscationEndpoint;
  } else if (endpoint.entryEndpoint) {
    const { address, transportProtocol } = endpoint.entryEndpoint;
    return { address, protocol: transportProtocol };
  } else {
    return endpoint;
  }
}
