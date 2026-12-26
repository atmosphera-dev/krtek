import { sprintf } from 'sprintf-js';

import { strings } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { colors, ColorVariables } from '../../../lib/foundations';
import { WireGuardSummary } from '../../wireguard';
import {
  ConnectionNames,
  ConnectionStatus,
  ConnectionTone,
  getStatusTone,
  TrafficNote,
} from './connection-status';
import { MullvadRowStatus } from './mullvad-row';

// The names of the two connections are the same in every language.
export const mullvadName = 'Mullvad';
export const wireGuardName = strings.wireguard;

const toneColors: Record<ConnectionTone, ColorVariables> = {
  positive: colors.hatYellow,
  neutral: colors.ink,
  muted: colors.value,
  paused: colors.grassGreen,
  negative: colors.nosePink,
};

export function getStatusColor(status: ConnectionStatus): ColorVariables {
  return toneColors[getStatusTone(status)];
}

export function getStatusLabel(status: ConnectionStatus): string {
  switch (status) {
    case 'connected':
      return messages.gettext('Connected');
    case 'connecting':
      return messages.gettext('Connecting...');
    case 'disconnected':
      return messages.gettext('Disconnected');
    case 'disconnecting':
      return messages.gettext('Disconnecting...');
    case 'blocking':
      return messages.gettext('Blocking...');
    case 'blocked':
      // TRANSLATORS: Status of a connection while the app blocks all of its traffic.
      return messages.pgettext('home-view', 'Blocked');
    case 'error':
      return messages.gettext('FAILED TO CONNECT');
    case 'waiting-for-mullvad':
      // TRANSLATORS: Status of WireGuard while it waits for Mullvad to be connected.
      return messages.pgettext('home-view', 'Waiting for Mullvad');
    case 'waiting-for-network':
      // TRANSLATORS: Status of WireGuard while the computer has no network.
      return messages.pgettext('home-view', 'Waiting for network');
    case 'paused':
      // TRANSLATORS: Status of WireGuard while it is paused on purpose.
      return messages.pgettext('home-view', 'Paused');
  }
}

export function getMullvadRowLabel(status: MullvadRowStatus): string {
  switch (status) {
    case 'out-of-time':
      return messages.pgettext('connect-view', 'Out of time');
    case 'device-removed':
      return messages.pgettext('device-management', 'Device is inactive');
    default:
      return getStatusLabel(status);
  }
}

export function getMullvadRowColor(status: MullvadRowStatus): ColorVariables {
  return status === 'out-of-time' || status === 'device-removed'
    ? toneColors.negative
    : getStatusColor(status);
}

export function getWireGuardRowLabel(
  status: ConnectionStatus,
  { pausedOn }: WireGuardSummary,
): string {
  if (status !== 'paused') {
    return getStatusLabel(status);
  }

  return sprintf(
    // TRANSLATORS: Status of WireGuard while it is paused because of the network the computer is on.
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(network)s - the name or address range of the network
    messages.pgettext('home-view', 'Paused on %(network)s'),
    {
      network:
        pausedOn ??
        // TRANSLATORS: Used in "Paused on this network" when the network has no name.
        messages.pgettext('home-view', 'this network'),
    },
  );
}

export function getConnectionNamesLabel(names: ConnectionNames): string {
  switch (names) {
    case 'mullvad':
      return mullvadName;
    case 'wireguard':
      return wireGuardName;
    case 'mullvad-and-wireguard':
      return `${mullvadName} + ${wireGuardName}`;
  }
}

export function getTrafficNoteLabel(note: TrafficNote): string {
  switch (note) {
    case 'direct':
      // TRANSLATORS: Shown while WireGuard is connected and Mullvad is off.
      return messages.pgettext('home-view', 'Other traffic goes out directly.');
    case 'lockdown':
      // TRANSLATORS: Shown while WireGuard is connected and Mullvad is off.
      return messages.pgettext('home-view', 'Other traffic is blocked: Lockdown mode is on.');
  }
}
