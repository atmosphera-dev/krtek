import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';
import {
  BlockedDnsReason,
  CurrentNetwork,
  DeleteTunnelError,
  ImportError,
  LocalGuard,
  LocalNetworkAccess,
  LocalNetworkStatus,
  LocalRule,
  LocalRuleInactiveReason,
  LocalRuleState,
  PauseReason,
  SaveProblem,
  SettingFault,
  SplitDnsPath,
  SplitDnsState,
  WifiUnknownReason,
  WireGuardProblem,
  WireGuardState,
  WireGuardStatus,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';
import { wifiNameText } from '../../../../shared/private-networks/wifi-name';
import { ConditionEntryProblem, ConditionsPreview, ConditionsProblem } from './conditions';
import { PolicyProblem } from './policy';
import { PolicyCondition, splitDnsNeedsAttention } from './policy';
import { RangeProblem, rangesOutside } from './ranges';
import { SplitDnsProblem } from './split-dns-draft';
import { domainText, normalizeDomain } from './split-dns-policy';

// The wording is Android's. "New wording" marks what Android says differently or not at all.

/** Everything that can go wrong in an editor or with a switch. */
export type EditorProblem =
  | 'conflict'
  | 'invalid-rule'
  | 'save-failed'
  | 'service-away'
  | 'unsupported'
  | SaveProblem
  | 'split-dns-incomplete'
  | RangeProblem
  | SplitDnsProblem
  | ConditionEntryProblem
  | ConditionsProblem;

export function problemText(problem: EditorProblem): string {
  switch (problem) {
    case 'conflict':
      // New wording.
      return messages.pgettext(
        'local-network-rules-feature',
        'This was also changed somewhere else. Your changes are still here. Save replaces the other change.',
      );
    case 'invalid-rule':
      return messages.pgettext(
        'local-network-rules-feature',
        'Check the name, local addresses and Wi-Fi names.',
      );
    case 'save-failed':
      return messages.pgettext(
        'local-network-rules-feature',
        'Not saved. The settings from before still apply.',
      );
    case 'disk-full':
      return messages.pgettext(
        'local-network-rules-feature',
        'Not saved: the disk is full. The settings from before still apply.',
      );
    case 'disk-not-writable':
      return messages.pgettext(
        'local-network-rules-feature',
        'Not saved: the disk can’t be written to. The settings from before still apply.',
      );
    case 'service-away':
      return messages.pgettext(
        'local-network-rules-feature',
        'Krtek’s service does not answer. This may not be saved.',
      );
    case 'unsupported':
      // New wording.
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This is not available in this version yet.',
      );
    case 'range-invalid':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Enter a network and prefix length, like 192.168.1.0/24.',
      );
    case 'default-route':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Default routes can’t be selected. Choose specific ranges.',
      );
    case 'range-duplicate':
      return messages.pgettext('wireguard-tunnel-feature', 'Remove the duplicate routed range.');
    case 'range-is-local':
    case 'range-used-twice':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'A routed range is already used by a local network rule.',
      );
    case 'wifi-name-invalid':
      return messages.pgettext('wireguard-tunnel-feature', 'Enter a Wi-Fi name of 1 to 32 bytes.');
    case 'condition-range-invalid':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Enter an IP range like 192.168.1.0/24.',
      );
    case 'duplicate':
      return messages.pgettext('wireguard-tunnel-feature', 'Already added');
    case 'pending-entry':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Add or clear the pending entry before saving.',
      );
    case 'no-condition':
      return messages.pgettext('wireguard-tunnel-feature', 'Add a Wi-Fi name or IP range.');
    default:
      return splitDnsProblemText(problem);
  }
}

function splitDnsProblemText(problem: SplitDnsProblem | 'split-dns-incomplete'): string {
  switch (problem) {
    case 'split-dns-incomplete':
      return messages.pgettext(
        'split-dns-feature',
        'Check the domains, DNS server IP and network.',
      );
    case 'invalid-domain':
      return messages.pgettext('split-dns-feature', 'Enter a domain, like home.arpa.');
    case 'duplicate-domain':
      return messages.pgettext('split-dns-feature', 'This domain is already listed.');
    case 'missing-domain':
      return messages.pgettext('split-dns-feature', 'Add at least one domain.');
    case 'invalid-resolver':
      return messages.pgettext('split-dns-feature', 'Enter a DNS server IP, like 192.168.1.1.');
    case 'conflicting-paths':
      return messages.pgettext('split-dns-feature', 'Choose one DNS path.');
    case 'missing-tunnel':
      return messages.pgettext('split-dns-feature', 'Choose a WireGuard tunnel.');
    case 'tunnel-cannot-reach-resolver':
      return messages.pgettext(
        'split-dns-feature',
        'This tunnel can’t reach that DNS server. Check the IP or AllowedIPs.',
      );
    case 'missing-local-rule':
      return messages.pgettext('split-dns-feature', 'Choose a local network.');
    case 'resolver-not-covered':
      return messages.pgettext('split-dns-feature', 'No local rule includes this IP.');
  }
}

/** Why the settings can't be edited, or undefined when they can. */
export function policyConditionText(condition: PolicyCondition): string | undefined {
  switch (condition) {
    case 'unreadable':
      return messages.pgettext(
        'local-network-rules-feature',
        'This version of Krtek can’t read your saved WireGuard and local settings. They have not been changed. Update Krtek.',
      );
    // Its own page says so.
    case 'split-dns-invalid':
    case 'loading':
    case 'ready':
      return undefined;
  }
}

function settingFaultText(fault: SettingFault): string {
  switch (fault) {
    case 'missing':
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(setting)s - the name of a setting in a WireGuard configuration, such as "MTU"
      return messages.pgettext('wireguard-tunnel-feature', '%(setting)s is missing.');
    case 'wrong':
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(setting)s - the name of a setting in a WireGuard configuration, such as "MTU"
      return messages.pgettext('wireguard-tunnel-feature', '%(setting)s has a wrong value.');
    case 'twice':
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(setting)s - the name of a setting in a WireGuard configuration, such as "MTU"
      return messages.pgettext('wireguard-tunnel-feature', '%(setting)s is there twice.');
  }
}

export function importErrorText(error: ImportError): string {
  if (typeof error === 'object') {
    return sprintf(settingFaultText(error.fault), { setting: error.name });
  }
  switch (error) {
    case 'invalid-input':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This is not a WireGuard or AmneziaWG configuration.',
      );
    case 'input-too-large':
      return messages.pgettext('wireguard-tunnel-feature', 'This configuration is too large.');
    case 'link-damaged':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This link is cut off or changed. Copy the whole link again.',
      );
    case 'link-too-new':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This link was made by a newer Amnezia version.',
      );
    case 'subscription-link':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Amnezia Premium and Free keys aren’t supported.',
      );
    case 'admin-link':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This link gives full access to a server. Share a connection instead.',
      );
    case 'unsupported-protocol':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This link uses a protocol Krtek doesn’t support.',
      );
    case 'several-connections':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This link has several connections. Share just one.',
      );
    case 'no-client-configuration':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This link has no connection to import.',
      );
    case 'picture-too-large':
      return messages.pgettext('wireguard-tunnel-feature', 'This picture is too large.');
    case 'file-unreadable':
      return messages.pgettext('wireguard-tunnel-feature', 'This file can’t be opened.');
    case 'no-qr-code':
      return messages.pgettext('wireguard-tunnel-feature', 'There is no QR code in this picture.');
    case 'preview-expired':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This review expired. Cancel and import the configuration again.',
      );
    case 'policy-changed':
      return messages.pgettext(
        'local-network-rules-feature',
        'This list changed. Review and save again.',
      );
    case 'unsupported':
    case 'disk-full':
    case 'disk-not-writable':
    case 'range-used-twice':
      return problemText(error);
    case 'unavailable':
    case 'unexpected':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Couldn’t import the WireGuard tunnel. Try again.',
      );
  }
}

/** The error on the review page. */
export function importSaveErrorText(error: ImportError): string {
  switch (error) {
    case 'unavailable':
      return problemText('service-away');
    case 'invalid-input':
    case 'unexpected':
      return problemText('save-failed');
    default:
      return importErrorText(error);
  }
}

export function deleteTunnelErrorText(error: DeleteTunnelError | 'service-away'): string {
  switch (error) {
    case 'conflict':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'The WireGuard tunnel or local settings changed. Review your settings and try again.',
      );
    case 'in-use-by-split-dns':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Split DNS uses the WireGuard tunnel. Change the split DNS path or turn off split DNS before deleting the tunnel.',
      );
    case 'unsupported':
    case 'range-used-twice':
      return problemText(error);
    case 'disk-full':
      return messages.pgettext('wireguard-tunnel-feature', 'Not deleted: the disk is full.');
    case 'disk-not-writable':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Not deleted: the disk can’t be written to.',
      );
    case 'service-away':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Krtek’s service does not answer. The tunnel may not be deleted.',
      );
    case 'failed':
      return messages.pgettext('wireguard-tunnel-feature', 'The tunnel was not deleted.');
  }
}

export function pausedText(reason: PauseReason, network?: CurrentNetwork): string {
  return sprintf(
    // TRANSLATORS: WireGuard is paused because of the network that the computer is on.
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(network)s - a Wi-Fi name, an IP range, "cellular" or "this network"
    messages.pgettext('wireguard-tunnel-feature', 'Paused on %(network)s'),
    { network: pausedOn(reason, network) },
  );
}

function pausedOn(reason: PauseReason, network?: CurrentNetwork): string {
  switch (reason.type) {
    case 'wifi':
      return wifiNameText(reason.wifiName);
    case 'range':
      return reason.cidr;
    case 'no-match':
    case 'unknown':
      if (network?.wifiName !== undefined) {
        return wifiNameText(network.wifiName);
      }
      return network?.transport === 'cellular'
        ? messages.pgettext('wireguard-tunnel-feature', 'cellular')
        : messages.pgettext('wireguard-tunnel-feature', 'this network');
  }
}

/** The line under "Use WireGuard tunnel". */
export function wireGuardStatusText(
  tunnel: WireGuardTunnel,
  status: WireGuardStatus | undefined,
  now: number,
  observesNetworks = true,
  isUnprotected = false,
): string {
  if (!tunnel.enabled) {
    // A tunnel that has to be imported again says so while it is off, too.
    return status?.state.type === 'keys-unavailable'
      ? stateText(status.state)
      : messages.pgettext('wireguard-tunnel-feature', 'Off');
  } else if (isUnprotected) {
    return messages.pgettext('wireguard-tunnel-feature', 'Not protected');
  }
  switch (status?.state.type) {
    case 'connected':
      return handshakeText(now - status.state.lastHandshake);
    case 'paused':
      return pausedText(status.state.reason, status.network);
    case 'waiting-for-network':
      return observesNetworks
        ? stateText(status.state)
        : // New wording.
          messages.pgettext(
            'wireguard-tunnel-feature',
            'Waiting. Conditions are not available yet.',
          );
    case 'connecting':
    case 'failed':
      return status.problem === undefined
        ? stateText(status.state)
        : wireGuardProblemText(status.problem);
    default:
      return stateText(status?.state);
  }
}

export function damagedTunnelText(): string {
  return messages.pgettext(
    'wireguard-tunnel-feature',
    'A damaged setting keeps this tunnel off. Check its ranges and conditions.',
  );
}

/** Why the tunnel doesn't connect yet. */
function wireGuardProblemText(problem: WireGuardProblem): string {
  switch (problem) {
    case 'keys-unreadable':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'The keys of this tunnel can’t be read now. Krtek keeps trying.',
      );
    case 'server-not-found':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'The server’s name was not found. Krtek keeps trying.',
      );
    case 'no-network':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'There is no network. Krtek keeps trying.',
      );
    case 'no-answer':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'No answer from the server. Krtek keeps trying.',
      );
    case 'system-refused':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'The system refused the tunnel. Krtek keeps trying.',
      );
    case 'configuration-unusable':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'This configuration can’t be used here. Krtek keeps trying.',
      );
    case 'mullvad-not-connected':
      return stateText({ type: 'waiting-for-mullvad' });
  }
}

/** What the switch does to the ranges of the tunnel. They are only blocked while that works. */
export function tunnelScopeText(isUnprotected: boolean): string {
  return isUnprotected
    ? // New wording: Android has its longer text here, which would move the buttons below.
      messages.pgettext(
        'wireguard-tunnel-feature',
        'Not protected: traffic to these ranges can go out directly.',
      )
    : messages.pgettext(
        'wireguard-tunnel-feature',
        'If the WireGuard tunnel is off or unavailable, its traffic is blocked.',
      );
}

/** Why WireGuard and local ranges are not blocked. On computers there is only one reason. */
export function unprotectedText(): string {
  // New wording: Android's reasons are about its VPN interface.
  return messages.pgettext(
    'local-network-rules-feature',
    'The system refused Krtek’s firewall rules. Until they are in place, traffic to your WireGuard and local ranges can go out directly.',
  );
}

const MAX_BLOCKED_RANGES = 4;

/** What a tunnel can't carry of its ranges, or undefined if it carries all of them. */
export function blockedRangesText(ranges: string[], allowedIps: string[]): string | undefined {
  const blocked = rangesOutside(ranges, allowedIps);
  // The rest of a large range can be in many pieces.
  const shown = blocked.slice(0, MAX_BLOCKED_RANGES);
  return blocked.length === 0
    ? undefined
    : sprintf(
        // New wording.
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(ranges)s - one or more address ranges, such as "192.168.1.0/24"
        messages.pgettext(
          'wireguard-tunnel-feature',
          'Not in the Allowed IPs of the tunnel, so only blocked: %(ranges)s',
        ),
        { ranges: shown.concat(blocked.length > shown.length ? ['...'] : []).join(', ') },
      );
}

// The states that read the same everywhere.
function stateText(state?: WireGuardState): string {
  switch (state?.type) {
    case 'waiting-for-mullvad':
      return messages.pgettext('wireguard-tunnel-feature', 'Waiting for Mullvad');
    case 'waiting-for-network':
      return messages.pgettext('wireguard-tunnel-feature', 'Waiting for network');
    case 'failed':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'Can’t start the tunnel. Krtek keeps trying.',
      );
    case 'keys-unavailable':
      return messages.pgettext(
        'wireguard-tunnel-feature',
        'The keys of this tunnel are gone or damaged. Import the configuration again.',
      );
    // The daemon starts it, or has not answered yet and is asked again.
    default:
      return messages.pgettext('wireguard-tunnel-feature', 'Connecting...');
  }
}

function handshakeText(elapsed: number): string {
  const seconds = Math.max(Math.floor(elapsed / 1000), 0);
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  if (hours > 0) {
    return sprintf(
      messages.pgettext('wireguard-tunnel-feature', 'Connected. Last handshake %(hours)d h ago'),
      { hours },
    );
  } else if (minutes > 0) {
    return sprintf(
      messages.pgettext(
        'wireguard-tunnel-feature',
        'Connected. Last handshake %(minutes)d min ago',
      ),
      { minutes },
    );
  }
  return sprintf(
    messages.pgettext('wireguard-tunnel-feature', 'Connected. Last handshake %(seconds)d s ago'),
    { seconds },
  );
}

/** The value of the "Auto-switch conditions" row. `paused` tells to draw it in green. */
export function conditionsRow(
  tunnel: WireGuardTunnel,
  status?: WireGuardStatus,
): { text: string; paused: boolean } {
  const { enabled, wifiNames, cidrs } = tunnel.conditions;
  const count = wifiNames.length + cidrs.length;
  const conditions = sprintf(
    messages.npgettext(
      'wireguard-tunnel-feature',
      '%(count)d condition',
      '%(count)d conditions',
      count,
    ),
    { count },
  );
  if (!enabled) {
    return { text: messages.pgettext('wireguard-tunnel-feature', 'Off'), paused: false };
  } else if (!tunnel.enabled) {
    return { text: messages.pgettext('wireguard-tunnel-feature', 'WireGuard off'), paused: false };
  } else if (status?.state.type === 'paused') {
    return { text: pausedText(status.state.reason, status.network), paused: true };
  } else if (status?.state.type === 'connected') {
    const text = sprintf(
      // TRANSLATORS: WireGuard is active, followed by how many conditions are set.
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(conditions)s - for example "2 conditions"
      messages.pgettext('wireguard-tunnel-feature', 'Active / %(conditions)s'),
      { conditions },
    );
    return { text, paused: false };
  }
  return { text: conditions, paused: false };
}

export function currentNetworkText(network?: CurrentNetwork): string {
  if (network === undefined) {
    return stateText({ type: 'waiting-for-network' });
  }
  const name = network.wifiName === undefined ? undefined : wifiNameText(network.wifiName);
  const label = name ?? transportText(network);
  const [address] = network.addresses;
  return address === undefined
    ? sprintf(messages.pgettext('wireguard-tunnel-feature', 'Currently on %(network)s'), {
        network: label,
      })
    : sprintf(
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(network)s - a Wi-Fi name or a kind of network, such as "Ethernet"
        // TRANSLATORS: %(address)s - the IP address and prefix length on that network
        messages.pgettext('wireguard-tunnel-feature', 'Currently on %(network)s (%(address)s)'),
        { network: label, address },
      );
}

function transportText({ transport }: CurrentNetwork): string {
  switch (transport) {
    case 'wifi':
      return messages.pgettext('wireguard-tunnel-feature', 'Wi-Fi');
    case 'ethernet':
      return messages.pgettext('wireguard-tunnel-feature', 'Ethernet');
    case 'cellular':
      return messages.pgettext('wireguard-tunnel-feature', 'cellular');
    case 'other':
      return messages.pgettext('wireguard-tunnel-feature', 'this network');
  }
}

/** What WireGuard does right now, with the saved conditions. */
export function liveConditionsText(
  tunnel: WireGuardTunnel,
  state: WireGuardState | undefined,
  saved: ConditionsPreview,
): string {
  const actual = liveStateText(tunnel, state);
  const match =
    saved.match === 'no-match'
      ? messages.pgettext('wireguard-tunnel-feature', 'No match')
      : saved.match === 'unknown'
        ? messages.pgettext('wireguard-tunnel-feature', 'Could not check this network')
        : undefined;
  return tunnel.conditions.enabled && match !== undefined ? `${match} / ${actual}` : actual;
}

function liveStateText(tunnel: WireGuardTunnel, state?: WireGuardState): string {
  if (!tunnel.enabled) {
    return messages.pgettext('wireguard-tunnel-feature', 'WireGuard off');
  } else if (state?.type === 'paused') {
    return messages.pgettext('wireguard-tunnel-feature', 'WireGuard paused');
  } else if (state?.type === 'connected') {
    return messages.pgettext('wireguard-tunnel-feature', 'WireGuard active');
  }
  return stateText(state);
}

/** What saving the changed conditions would do on this network. */
export function futureConditionsText(
  future: ConditionsPreview,
  tunnel: WireGuardTunnel,
  state?: WireGuardState,
): string {
  if (future.match === 'waiting-for-network') {
    return stateText({ type: 'waiting-for-network' });
  } else if (!future.connects) {
    return messages.pgettext('wireguard-tunnel-feature', 'After saving: WireGuard will pause');
  } else if (state?.type === 'waiting-for-mullvad') {
    return messages.pgettext('wireguard-tunnel-feature', 'After saving: Waiting for Mullvad');
  } else if (tunnel.routeThroughMullvad) {
    return messages.pgettext(
      'wireguard-tunnel-feature',
      'After saving: WireGuard can connect through Mullvad',
    );
  }
  return messages.pgettext('wireguard-tunnel-feature', 'After saving: WireGuard will connect');
}

/** The line above the rules, or undefined until the daemon has reported. */
export function forwardingText(
  policy: LocalNetworkAccess,
  status?: LocalNetworkStatus,
): string | undefined {
  if (status?.unprotected !== undefined) {
    return unprotectedText();
  }
  switch (status?.forwarding) {
    case undefined:
    case 'unknown':
      return undefined;
    case 'not-available':
      return messages.pgettext(
        'local-network-rules-feature',
        'Local forwarding is not available in this version yet.',
      );
    case 'off':
      return forwardingOffText(policy);
    case 'active':
      return messages.pgettext(
        'local-network-rules-feature',
        'Local rules are ready, even while Mullvad connects or cannot connect. Traffic is delivered only when a rule’s conditions are met and the local network is available.',
      );
    case 'paused':
      return messages.pgettext(
        'local-network-rules-feature',
        'Local delivery is paused. Connect or disconnect Mullvad to resume.',
      );
    case 'failed':
      return messages.pgettext(
        'local-network-rules-feature',
        'Local delivery is unavailable. Change a rule or reconnect Mullvad to try again.',
      );
  }
}

/**
 * What the user has to know about leaving a local network. Empty if there is nothing, and undefined
 * if this daemon never says.
 */
export function localGuardText(guard?: LocalGuard): string | undefined {
  // New wording, the same as on the command line.
  switch (guard) {
    case undefined:
      return undefined;
    case 'closed':
    case 'system':
      return '';
    case 'best-effort':
      return messages.pgettext(
        'local-network-rules-feature',
        'Best effort: this system can’t tell at once when it is on another network',
      );
    case 'several-cables':
      return messages.pgettext(
        'local-network-rules-feature',
        'Best effort: with several cables, one that is moved is not noticed',
      );
  }
}

function forwardingOffText(policy: LocalNetworkAccess): string {
  if (!policy.enabled) {
    return messages.pgettext(
      'local-network-rules-feature',
      'Local delivery is off. Turn on local network rules to use enabled rules.',
    );
  } else if (policy.rules.length === 0) {
    return messages.pgettext('local-network-rules-feature', 'Add a rule to start local delivery.');
  } else if (!policy.rules.some((rule) => rule.enabled)) {
    return messages.pgettext(
      'local-network-rules-feature',
      'Enable a rule to start local delivery.',
    );
  }
  return messages.pgettext('local-network-rules-feature', 'Local delivery is off.');
}

/** The body of "Enable local network rules?", in paragraphs. */
export function enableRulesText(status?: LocalNetworkStatus): string {
  if (status?.forwarding === 'not-available') {
    return messages.pgettext(
      'local-network-rules-feature',
      'You can add rules now. Local forwarding is not available in this version yet.',
    );
  }
  const delivery = messages.pgettext(
    'local-network-rules-feature',
    'Krtek delivers addresses in enabled rules when their conditions are met and the local network is available. Local delivery continues while Mullvad connects, reconnects or cannot connect.',
  );
  // New wording: Android names its own "Block connections without VPN".
  const rest = messages.pgettext(
    'local-network-rules-feature',
    'While Mullvad is disconnected, other connections are blocked with Lockdown mode on, and sent normally with it off.',
  );
  return `${delivery}\n\n${rest}`;
}

/** In place of the state of a rule, on one line. */
export function damagedRuleText(problem?: PolicyProblem): string {
  return problem === 'duplicate-rule'
    ? messages.pgettext('local-network-rules-feature', 'Damaged, so it is off. Delete it.')
    : messages.pgettext('local-network-rules-feature', 'Damaged, so it is off. Edit or delete it.');
}

export function ruleStateText(state?: LocalRuleState): string {
  switch (state?.type) {
    case undefined:
      return messages.pgettext('local-network-rules-feature', 'Waiting for rule status');
    case 'conditions-met':
      return messages.pgettext('local-network-rules-feature', 'Conditions met');
    case 'forwarding':
      return messages.pgettext('local-network-rules-feature', 'Forwarding');
    case 'inactive':
      return inactiveReasonText(state.reason);
  }
}

function inactiveReasonText(reason: LocalRuleInactiveReason): string {
  switch (reason) {
    case 'policy-off':
      return messages.pgettext('local-network-rules-feature', 'Local network rules are off');
    case 'rule-off':
      return messages.pgettext('local-network-rules-feature', 'Rule is off');
    case 'local-permission-missing':
      return messages.pgettext('local-network-rules-feature', 'Needs local network access');
    case 'location-permission-missing':
      return messages.pgettext('local-network-rules-feature', 'Needs precise location access');
    case 'background-location-missing':
      return messages.pgettext('local-network-rules-feature', 'Needs location access all the time');
    case 'location-off':
      return messages.pgettext('local-network-rules-feature', 'Turn on Location');
    case 'no-eligible-network':
      return messages.pgettext('local-network-rules-feature', 'No matching local network');
    case 'waiting-for-network-details':
      return messages.pgettext('local-network-rules-feature', 'Waiting for network details');
    case 'different-wifi':
      return messages.pgettext('local-network-rules-feature', 'Connected to a different Wi-Fi');
    case 'wifi-name-unknown':
      return messages.pgettext('local-network-rules-feature', 'Wi-Fi name is unavailable');
    case 'multiple-networks':
      return messages.pgettext('local-network-rules-feature', 'More than one network matches');
    case 'observer-unavailable':
      return messages.pgettext(
        'local-network-rules-feature',
        'Local network status is unavailable',
      );
  }
}

export type WifiRequestProblem = WifiUnknownReason | 'timed-out' | 'too-many-names';

/** What "Use connected Wi-Fi" says when it can't fill in a name. */
export function wifiRequestText(problem: WifiRequestProblem): string {
  switch (problem) {
    case 'permission-missing':
      return inactiveReasonText('location-permission-missing');
    case 'location-off':
      return messages.pgettext(
        'local-network-rules-feature',
        'Turn on Location to read the Wi-Fi name.',
      );
    case 'not-on-wifi':
      return messages.pgettext('local-network-rules-feature', 'Not connected to Wi-Fi');
    case 'multiple-wifi':
      return messages.pgettext('local-network-rules-feature', 'More than one Wi-Fi is connected');
    case 'pending':
      return messages.pgettext('local-network-rules-feature', 'Waiting for the Wi-Fi name');
    case 'timed-out':
      return messages.pgettext(
        'local-network-rules-feature',
        'The Wi-Fi name is not available yet. You can type it in.',
      );
    case 'too-many-names':
      return messages.pgettext(
        'local-network-rules-feature',
        'Remove a Wi-Fi name before adding another.',
      );
  }
}

export function ruleName(rule: Pick<LocalRule, 'name'>): string {
  return rule.name === ''
    ? messages.pgettext('local-network-rules-feature', 'Unnamed rule')
    : rule.name;
}

/** "Wi-Fi: Burrow", or that any network will do. */
export function ruleNetworkText(rule: LocalRule): string {
  return rule.wifiNames.length === 0
    ? messages.pgettext('local-network-rules-feature', 'Any Wi-Fi or wired network')
    : sprintf(
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(names)s - one or more Wi-Fi names
        messages.pgettext('local-network-rules-feature', 'Wi-Fi: %(names)s'),
        { names: rule.wifiNames.map(wifiNameText).join(', ') },
      );
}

/** "Home - Wi-Fi: Burrow", for choosing a rule. */
export function ruleLabel(rule: LocalRule): string {
  return `${ruleName(rule)} - ${ruleNetworkText(rule)}`;
}

export function splitDnsPathText(path: SplitDnsPath): string {
  switch (path) {
    case 'automatic':
      return messages.pgettext('split-dns-feature', 'Automatic');
    case 'tunnel':
      return messages.pgettext('split-dns-feature', 'WireGuard tunnel');
    case 'local':
      // New wording: Android says "Home Wi-Fi directly".
      return messages.pgettext('split-dns-feature', 'Local network directly');
  }
}

export function splitDnsPathHelp(path: SplitDnsPath, rule?: LocalRule): string {
  switch (path) {
    case 'automatic':
      return rule?.wifiNames.length === 0
        ? messages.pgettext(
            'split-dns-feature',
            'Use this rule wherever it applies, otherwise use WireGuard.',
          )
        : // New wording: Android says "home Wi-Fi".
          messages.pgettext(
            'split-dns-feature',
            'Use the local network at home and WireGuard when away.',
          );
    case 'tunnel':
      return messages.pgettext(
        'split-dns-feature',
        'Use WireGuard for these domains, even at home.',
      );
    case 'local':
      return messages.pgettext(
        'split-dns-feature',
        'Use your local network only when this rule applies.',
      );
  }
}

/** The line under a domain field. */
export function domainHelp(text: string): string | undefined {
  const domain = text === '' ? 'home.arpa.' : normalizeDomain(text);
  return (
    domain &&
    sprintf(
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(domain)s - a domain name, such as "home.arpa"
      messages.pgettext('split-dns-feature', 'Includes subdomains, like nas.%(domain)s.'),
      { domain: domainText(domain) },
    )
  );
}

/** Which local network an enabled split DNS uses. */
export function splitDnsUsedOnText(rule: LocalRule): string {
  return rule.wifiNames.length === 0
    ? messages.pgettext('split-dns-feature', 'Used on any Wi-Fi or wired network')
    : sprintf(
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(network)s - for example "Wi-Fi: Burrow"
        messages.pgettext('split-dns-feature', 'Used on %(network)s'),
        { network: ruleNetworkText(rule) },
      );
}

/** What keeps split DNS from being used, or undefined if nothing does. */
export function splitDnsStateText(
  state?: SplitDnsState,
  blocked: BlockedDnsReason[] = [],
): string | undefined {
  // New wording, the same as on the command line.
  switch (state) {
    case 'changing':
      return messages.pgettext('split-dns-feature', 'Changing');
    case 'port-in-use':
      return messages.pgettext(
        'split-dns-feature',
        'On, but another DNS server on this computer uses port 53, so system DNS is unchanged',
      );
    case 'failed':
      return messages.pgettext('split-dns-feature', 'Failed, trying again. The log says why');
    case 'active':
      return blocked.length > 0 ? blockedDnsText(blocked[0]) : undefined;
    case 'off':
    case undefined:
      return undefined;
  }
}

/** The command line also says which server it is. */
function blockedDnsText(reason: BlockedDnsReason): string {
  switch (reason.type) {
    case 'same-domain':
      return sprintf(
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(domain)s - a domain, for example "home.example"
        messages.pgettext(
          'split-dns-feature',
          'On, but a DNS server is blocked: it is also set for %(domain)s',
        ),
        { domain: reason.domain },
      );
    case 'one-label':
      return sprintf(
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(name)s - a name without a dot, for example "nas"
        messages.pgettext(
          'split-dns-feature',
          'On, but a DNS server is blocked: ResolveUnicastSingleLabel=yes would send it "%(name)s"',
        ),
        { name: reason.entry },
      );
    case 'earlier-lookups':
      return messages.pgettext(
        'split-dns-feature',
        'On, but a DNS server is blocked for two minutes: earlier lookups could still reach it',
      );
  }
}

/** On the split DNS page, where the settings can be repaired. Other pages can't be edited. */
export function splitDnsRepairText(): string {
  return messages.pgettext(
    'split-dns-feature',
    'The saved split DNS settings are invalid. Edit them to fix this.',
  );
}

/** The value of the "Split DNS" rows in the WireGuard page and in Settings. */
export function splitDnsRowText(
  condition: PolicyCondition,
  enabled: boolean,
  state?: SplitDnsState,
  blocked?: BlockedDnsReason[],
): string {
  if (splitDnsNeedsAttention(condition, state, blocked)) {
    return messages.pgettext('split-dns-feature', 'Needs attention');
  }
  return enabled
    ? messages.pgettext('split-dns-feature', 'On')
    : messages.pgettext('split-dns-feature', 'Off');
}
