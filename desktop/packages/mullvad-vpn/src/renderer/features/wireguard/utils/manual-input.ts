import { messages } from '../../../../shared/gettext';
import { ManualTunnelInput } from '../../../../shared/private-networks/types';

export type ManualFieldName = keyof ManualTunnelInput;

export interface ManualField {
  name: ManualFieldName;
  required?: boolean;
  /** Masked while typing. */
  secret?: boolean;
}

/** In the order of the form. */
export const manualFields: ManualField[] = [
  { name: 'privateKey', required: true, secret: true },
  { name: 'addresses', required: true },
  { name: 'dns' },
  { name: 'mtu' },
  { name: 'publicKey', required: true },
  { name: 'presharedKey', secret: true },
  { name: 'allowedIps', required: true },
  { name: 'endpoint', required: true },
  { name: 'keepalive' },
];

/** What is in the form right now. Pass it on at once and keep nothing of it. */
export function readManualInput(form: FormData): ManualTunnelInput {
  const read = (name: ManualFieldName) => {
    const value = form.get(name);
    return typeof value === 'string' ? value : '';
  };
  return {
    privateKey: read('privateKey'),
    addresses: read('addresses'),
    dns: read('dns'),
    mtu: read('mtu'),
    publicKey: read('publicKey'),
    presharedKey: read('presharedKey'),
    allowedIps: read('allowedIps'),
    endpoint: read('endpoint'),
    keepalive: read('keepalive'),
  };
}

/** All that a component may remember about the form. */
export interface ManualInputProgress {
  started: boolean;
  complete: boolean;
}

export function manualInputProgress(input: ManualTunnelInput): ManualInputProgress {
  return {
    started: manualFields.some(({ name }) => input[name] !== ''),
    complete: manualFields.every(({ name, required }) => !required || input[name].trim() !== ''),
  };
}

export function manualFieldLabel(name: ManualFieldName): string {
  switch (name) {
    case 'privateKey':
      return messages.pgettext('wireguard-tunnel-feature', 'Private key');
    case 'addresses':
      return messages.pgettext('wireguard-tunnel-feature', 'Tunnel addresses');
    case 'dns':
      return messages.pgettext('wireguard-tunnel-feature', 'DNS (optional)');
    case 'mtu':
      return messages.pgettext('wireguard-tunnel-feature', 'MTU (optional)');
    case 'publicKey':
      return messages.pgettext('wireguard-tunnel-feature', 'Peer public key');
    case 'presharedKey':
      return messages.pgettext('wireguard-tunnel-feature', 'Preshared key (optional)');
    case 'allowedIps':
      return messages.pgettext('wireguard-tunnel-feature', 'Allowed IPs');
    case 'endpoint':
      return messages.pgettext('wireguard-tunnel-feature', 'Peer endpoint');
    case 'keepalive':
      return messages.pgettext('wireguard-tunnel-feature', 'Persistent keepalive (optional)');
  }
}
