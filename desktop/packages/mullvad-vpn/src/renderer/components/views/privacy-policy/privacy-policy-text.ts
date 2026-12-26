import { messages } from '../../../../shared/gettext';

// Android's `krtek_privacy_policy_body`, with what is different on a computer. Has to be changed
// together with what the app and the daemon send.
export function getPrivacyPolicyParagraphs(): string[] {
  return [
    messages.pgettext(
      'privacy-policy-view',
      'Krtek does not track how you use the app and does not automatically upload crash reports or logs. It keeps your settings and diagnostic logs on your computer.',
    ),
    messages.pgettext(
      'privacy-policy-view',
      'Krtek saves your Mullvad account number on this computer and sends it to Mullvad to sign in and renew access. Krtek also contacts Mullvad to register this device, fetch the server list, and look up your public IP and approximate location. The IP lookup can run while Mullvad is disconnected.',
    ),
    messages.pgettext(
      'privacy-policy-view',
      'Without Route through Mullvad, a WireGuard tunnel connects directly to the server you set, and a hostname is looked up with your current network’s DNS. With it, the connection and the lookup both go through Mullvad’s tunnel and use that tunnel’s DNS. With split DNS on, matching names are sent only to your chosen split DNS server and fail if it can’t be reached; other names use your usual DNS.',
    ),
    messages.pgettext(
      'privacy-policy-view',
      'Report a problem in Settings opens a blank GitHub issue. A report started elsewhere in the app opens GitHub with your text, the app version and your operating system filled in, before you post it. Logs are never attached; you can share them separately. Leave private details out of anything you share.',
    ),
    messages.pgettext('privacy-policy-view', 'Krtek is open source. Its code is on GitHub.'),
  ];
}
