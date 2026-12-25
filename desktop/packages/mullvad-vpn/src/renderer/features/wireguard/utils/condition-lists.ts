import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';
import { wifiNameText } from '../../../../shared/private-networks/wifi-name';
import { ConditionsDraft } from '../../private-networks/utils/conditions';

export interface ConditionEntry {
  /** The exact stored value, which can be bytes that are no text. */
  id: string;
  text: string;
}

export interface ConditionListTexts {
  heading: string;
  entries: ConditionEntry[];
  fieldLabel: string;
  typed: string;
  problemText?: string;
  addCurrentText: string;
  /** False when the network is unknown or already in the list. The button stays, dimmed. */
  canAddCurrent: boolean;
}

interface ConditionsInput {
  draft: ConditionsDraft;
  wifiProblemText?: string;
  cidrProblemText?: string;
  currentWifiText?: string;
  currentSubnet?: string;
}

/** What the two lists on the auto-switch page show. */
export function conditionLists({
  draft,
  wifiProblemText,
  cidrProblemText,
  currentWifiText,
  currentSubnet,
}: ConditionsInput): { wifi: ConditionListTexts; ranges: ConditionListTexts } {
  const { wifiNames, cidrs } = draft.conditions;
  const wifiEntries = wifiNames.map((name) => ({ id: name, text: wifiNameText(name) }));

  return {
    wifi: {
      heading: messages.pgettext('wireguard-tunnel-feature', 'Wi-Fi networks (SSID)'),
      entries: wifiEntries,
      fieldLabel: messages.pgettext('wireguard-tunnel-feature', 'Wi-Fi name'),
      typed: draft.wifiText,
      problemText: wifiProblemText,
      addCurrentText:
        currentWifiText === undefined
          ? // New wording.
            messages.pgettext('wireguard-tunnel-feature', 'Add current Wi-Fi')
          : sprintf(
              // TRANSLATORS: Available placeholders:
              // TRANSLATORS: %(network)s - the name of the Wi-Fi that the computer is on
              messages.pgettext('wireguard-tunnel-feature', 'Add current Wi-Fi (%(network)s)'),
              { network: currentWifiText },
            ),
      canAddCurrent:
        currentWifiText !== undefined && !wifiEntries.some(({ text }) => text === currentWifiText),
    },
    ranges: {
      heading: messages.pgettext('wireguard-tunnel-feature', 'DHCP IP ranges (CIDR)'),
      entries: cidrs.map((cidr) => ({ id: cidr, text: cidr })),
      fieldLabel: messages.pgettext('wireguard-tunnel-feature', 'IP range'),
      typed: draft.cidrText,
      problemText: cidrProblemText,
      addCurrentText:
        currentSubnet === undefined
          ? // New wording.
            messages.pgettext('wireguard-tunnel-feature', 'Add current subnet')
          : sprintf(
              // New wording: Android says "Wi-Fi subnet", but a cable counts too.
              // TRANSLATORS: Available placeholders:
              // TRANSLATORS: %(range)s - the IP range of the network that the computer is on
              messages.pgettext('wireguard-tunnel-feature', 'Add current subnet (%(range)s)'),
              { range: currentSubnet },
            ),
      canAddCurrent: currentSubnet !== undefined && !cidrs.includes(currentSubnet),
    },
  };
}
