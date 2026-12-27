import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';
import { DnsCheckAnswer, PingProbe, ToolRoute } from '../../../../shared/private-networks/types';
import { DnsRoute } from './dns-check-session';
import { PingMessage, PingSummary } from './ping-session';

// The wording is Android's. "New wording" marks what Android says differently or not at all.

export interface Detail {
  text: string;
  error: boolean;
}

const detail = (text: string): Detail => ({ text, error: false });
const errorDetail = (text: string): Detail => ({ text, error: true });

export function routeTitle(route: ToolRoute): string {
  switch (route.kind) {
    case 'unknown':
      return messages.pgettext('tools-feature', 'Route unknown');
    case 'wireguard':
      return messages.pgettext('tools-feature', 'WireGuard tunnel');
    case 'local':
      // New wording: Android says "Local Wi-Fi (direct)".
      return messages.pgettext('tools-feature', 'Local network (direct)');
    case 'mullvad':
      return messages.pgettext('tools-feature', 'Mullvad VPN');
    case 'direct':
      return messages.pgettext('tools-feature', 'Direct (no VPN)');
    case 'blocked':
      return messages.pgettext('tools-feature', 'Blocked');
    case 'mullvad-dns':
      return messages.pgettext('tools-feature', 'Mullvad VPN DNS');
    case 'system-dns':
      return messages.pgettext('tools-feature', 'System DNS (direct)');
  }
}

/** The lines under the title of a route: what matched, and the network or the reason. */
export function routeDetails(route: ToolRoute): Detail[] {
  const suffix = route.blockReason === 'split-dns-unavailable' ? undefined : route.suffix;
  const matched = [
    route.range &&
      sprintf(messages.pgettext('tools-feature', 'Routed range: %(range)s'), {
        range: route.range,
      }),
    route.rule &&
      sprintf(messages.pgettext('tools-feature', 'Rule: %(rule)s'), { rule: route.rule }),
    suffix &&
      sprintf(messages.pgettext('tools-feature', 'Split DNS: %(domain)s'), {
        domain: withoutFinalDot(suffix),
      }),
    route.relay && relayText(route, route.relay),
  ];
  return [...matched.flatMap((text) => (text ? [detail(text)] : [])), ...lastDetail(route)];
}

function relayText(route: ToolRoute, relay: string): string {
  return route.kind === 'wireguard'
    ? sprintf(
        // TRANSLATORS: WireGuard traffic goes through a Mullvad server.
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(relay)s - the location of the server
        messages.pgettext('tools-feature', 'Via Mullvad: %(relay)s'),
        { relay },
      )
    : sprintf(messages.pgettext('tools-feature', 'Relay: %(relay)s'), { relay });
}

function lastDetail(route: ToolRoute): Detail[] {
  if (route.kind === 'blocked') {
    const reason = blockReasonText(route);
    return reason === undefined ? [] : [errorDetail(reason)];
  } else if (route.kind === 'unknown') {
    return [detail(messages.pgettext('tools-feature', 'The device did not report the route.'))];
  }
  return [detail(interfaceText(route))];
}

function interfaceText({ interfaceName, transport, wifiName }: ToolRoute): string {
  if (interfaceName === undefined) {
    return messages.pgettext('tools-feature', 'Interface unavailable');
  }
  switch (transport) {
    case 'wifi':
      return sprintf(messages.pgettext('tools-feature', 'Wi-Fi: %(network)s'), {
        network: wifiName === undefined ? interfaceName : `${wifiName} (${interfaceName})`,
      });
    case 'ethernet':
      return sprintf(messages.pgettext('tools-feature', 'Ethernet: %(network)s'), {
        network: interfaceName,
      });
    case 'cellular':
      return sprintf(messages.pgettext('tools-feature', 'Cellular: %(network)s'), {
        network: interfaceName,
      });
    default:
      return interfaceName;
  }
}

function blockReasonText({ blockReason, suffix }: ToolRoute): string | undefined {
  switch (blockReason) {
    case 'unspecified':
      return undefined;
    case 'kill-switch':
      return messages.pgettext('tools-feature', 'Nothing sent. Kill switch is on.');
    case 'waiting-for-mullvad':
      return messages.pgettext('tools-feature', 'Nothing sent. Waiting for Mullvad.');
    case 'wireguard-off':
      return messages.pgettext('tools-feature', 'Nothing sent. WireGuard is off.');
    case 'wireguard-unavailable':
      return messages.pgettext('tools-feature', 'Nothing sent. WireGuard is unavailable.');
    case 'not-in-allowed-ips':
      return messages.pgettext(
        'tools-feature',
        'Nothing sent. Not in the Allowed IPs of the tunnel.',
      );
    case 'local-icmp-unsupported':
      return messages.pgettext(
        'tools-feature',
        'Local network sharing forwards TCP and UDP only (ICMP ping is not supported over local rules).',
      );
    case 'mullvad-connecting':
      return messages.pgettext('tools-feature', 'Nothing sent. Mullvad is connecting.');
    case 'mullvad-blocked':
      return messages.pgettext('tools-feature', 'Nothing sent. Mullvad is blocked.');
    case 'split-dns-unavailable':
      return sprintf(
        // New wording: Android says "local Wi-Fi".
        messages.pgettext(
          'tools-feature',
          'Split DNS matched %(domain)s. Neither the local network nor WireGuard is active.',
        ),
        { domain: withoutFinalDot(suffix ?? '') },
      );
    case 'private-dns':
      return privateDnsText();
  }
}

// New wording: Android names its Private DNS setting.
function privateDnsText(): string {
  return messages.pgettext('tools-feature', 'The system requires encrypted DNS.');
}

function withoutFinalDot(domain: string): string {
  return domain.replace(/\.$/, '');
}

export function dnsFamilyText(ipv6: boolean): string {
  return ipv6
    ? messages.pgettext('tools-feature', 'AAAA (IPv6)')
    : messages.pgettext('tools-feature', 'A (IPv4)');
}

export function dnsServerText({ route, server }: DnsRoute): string {
  if (server !== undefined) {
    return server;
  }
  return route.kind === 'blocked'
    ? messages.pgettext('tools-feature', 'None - no query sent')
    : // New wording: Android says "Not reported by Android".
      messages.pgettext('tools-feature', 'Not reported');
}

export function dnsStatusText({ responseCode, outcome }: DnsCheckAnswer): string {
  switch (responseCode) {
    case 0:
      return 'NOERROR';
    case 2:
      return 'SERVFAIL';
    case 3:
      return 'NXDOMAIN';
    case 5:
      return 'REFUSED';
    case undefined:
      return outcome === 'blocked'
        ? messages.pgettext('tools-feature', 'Blocked')
        : outcome === 'timeout'
          ? messages.pgettext('tools-feature', 'Timeout')
          : dnsUnavailableText();
    default:
      return sprintf(messages.pgettext('tools-feature', 'DNS response code %(code)d'), {
        code: responseCode,
      });
  }
}

export function dnsUnavailableText(): string {
  return messages.pgettext('tools-feature', 'DNS check unavailable.');
}

/** The line that explains a failed answer. */
export function dnsStatusDetail(answer: DnsCheckAnswer): string | undefined {
  if (answer.route.blockReason === 'split-dns-unavailable') {
    return messages.pgettext('tools-feature', 'No route to the split DNS server.');
  } else if (answer.route.blockReason === 'private-dns') {
    return privateDnsText();
  } else if (answer.responseCode === 3) {
    return messages.pgettext('tools-feature', 'Domain not found.');
  } else if (answer.responseCode === 2) {
    return messages.pgettext('tools-feature', 'The server could not answer.');
  } else if (answer.outcome === 'timeout') {
    return messages.pgettext('tools-feature', 'No reply from the server.');
  }
  return undefined;
}

export function toolUnsupportedText(): string {
  // New wording.
  return messages.pgettext('tools-feature', 'This is not available in this version yet.');
}

export function pingMessageText(message: PingMessage): string {
  switch (message) {
    case 'lookup-failed':
      return messages.pgettext('tools-feature', 'Could not resolve the hostname.');
    case 'private-dns':
      return messages.pgettext(
        'tools-feature',
        'The system requires encrypted DNS. Enter an IP address to ping.',
      );
    case 'network-changed':
      return messages.pgettext('tools-feature', 'Network changed. Ping again.');
    case 'unsupported':
      return toolUnsupportedText();
  }
}

export function millisecondsText(milliseconds: number, locale?: string): string {
  // The language for testing translations isn't one that the system knows.
  const numberLocale = locale === 'sv-rö' ? 'sv' : locale;
  const number = new Intl.NumberFormat(numberLocale, { maximumFractionDigits: 1 }).format(
    milliseconds,
  );
  // TRANSLATORS: Available placeholders:
  // TRANSLATORS: %(number)s - a number of milliseconds
  return sprintf(messages.pgettext('tools-feature', '%(number)s ms'), { number });
}

export function pingProbeText(probe: PingProbe, locale?: string): Detail {
  switch (probe.outcome) {
    case 'reply':
      return detail(millisecondsText(probe.latencyMs ?? 0, locale));
    case 'timeout':
      return errorDetail(messages.pgettext('tools-feature', 'Timeout'));
    case 'unreachable':
      return errorDetail(messages.pgettext('tools-feature', 'Unreachable'));
  }
}

export function pingCountsText({ sent, received, loss }: PingSummary): string {
  return loss === undefined
    ? messages.pgettext('tools-feature', '0 sent')
    : sprintf(
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(sent)d - how many packets were sent
        // TRANSLATORS: %(received)d - how many replies came back
        // TRANSLATORS: %(loss)d - how many percent got no reply
        messages.pgettext(
          'tools-feature',
          '%(sent)d sent / %(received)d received / %(loss)d%% loss',
        ),
        { sent, received, loss },
      );
}

/** Undefined when nothing was sent. */
export function pingAverageText(
  { averageMs, loss }: PingSummary,
  locale?: string,
): string | undefined {
  if (averageMs !== undefined) {
    return sprintf(
      // TRANSLATORS: The average time of all replies.
      // TRANSLATORS: Available placeholders:
      // TRANSLATORS: %(time)s - for example "22.5 ms"
      messages.pgettext('tools-feature', 'avg %(time)s'),
      { time: millisecondsText(averageMs, locale) },
    );
  }
  return loss === undefined ? undefined : messages.pgettext('tools-feature', 'No replies');
}
