// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/tool-texts.h"

#include "private-networks/domain-name.h"

#include <cmath>

using namespace Qt::StringLiterals;

namespace krtek::tools {
namespace {

using networks::BlockReason;
using networks::DnsAnswer;
using networks::Route;
using networks::RouteKind;

QString encryptedDnsText(const Catalog &catalog) {
    return catalog.text(translatable("tools-feature", "The system requires encrypted DNS."));
}

QString interfaceText(const Route &route, const Catalog &catalog) {
    if (!route.interfaceName)
        return catalog.text(translatable("tools-feature", "Interface unavailable"));
    const QString &name = *route.interfaceName;
    if (route.transport == "wifi"_L1)
        return catalog.text(
            translatable("tools-feature", "Wi-Fi: %(network)s"),
            {{u"network"_s, route.wifiName ? *route.wifiName + u" ("_s + name + u')' : name}});
    if (route.transport == "ethernet"_L1)
        return catalog.text(translatable("tools-feature", "Ethernet: %(network)s"),
                            {{u"network"_s, name}});
    if (route.transport == "cellular"_L1)
        return catalog.text(translatable("tools-feature", "Cellular: %(network)s"),
                            {{u"network"_s, name}});
    return name;
}

QString blockReasonText(const Route &route, const Catalog &catalog) {
    switch (route.blockReason) {
    case BlockReason::Unspecified:
        return {};
    case BlockReason::KillSwitch:
        return catalog.text(translatable("tools-feature", "Nothing sent. Kill switch is on."));
    case BlockReason::WaitingForMullvad:
        return catalog.text(translatable("tools-feature", "Nothing sent. Waiting for Mullvad."));
    case BlockReason::WireGuardOff:
        return catalog.text(translatable("tools-feature", "Nothing sent. WireGuard is off."));
    case BlockReason::WireGuardUnavailable:
        return catalog.text(
            translatable("tools-feature", "Nothing sent. WireGuard is unavailable."));
    case BlockReason::NotInAllowedIps:
        return catalog.text(
            translatable("tools-feature", "Nothing sent. Not in the Allowed IPs of the tunnel."));
    case BlockReason::LocalIcmpUnsupported:
        return catalog.text(translatable("tools-feature",
                                         "Local network sharing forwards TCP and UDP only (ICMP "
                                         "ping is not supported over local rules)."));
    case BlockReason::MullvadConnecting:
        return catalog.text(translatable("tools-feature", "Nothing sent. Mullvad is connecting."));
    case BlockReason::MullvadBlocked:
        return catalog.text(translatable("tools-feature", "Nothing sent. Mullvad is blocked."));
    case BlockReason::SplitDnsUnavailable:
        return catalog.text(
            translatable("tools-feature", "Split DNS matched %(domain)s. Neither the local network "
                                          "nor WireGuard is active."),
            {{u"domain"_s, networks::withoutFinalDot(route.suffix.value_or(QString()))}});
    case BlockReason::PrivateDns:
        return encryptedDnsText(catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace

QString routeTitle(const Route &route, const Catalog &catalog) {
    switch (route.kind) {
    case RouteKind::Unknown:
        return catalog.text(translatable("tools-feature", "Route unknown"));
    case RouteKind::WireGuard:
        return catalog.text(translatable("tools-feature", "WireGuard tunnel"));
    case RouteKind::Local:
        return catalog.text(translatable("tools-feature", "Local network (direct)"));
    case RouteKind::Mullvad:
        return catalog.text(translatable("tools-feature", "Mullvad VPN"));
    case RouteKind::Direct:
        return catalog.text(translatable("tools-feature", "Direct (no VPN)"));
    case RouteKind::Blocked:
        return catalog.text(translatable("tools-feature", "Blocked"));
    case RouteKind::MullvadDns:
        return catalog.text(translatable("tools-feature", "Mullvad VPN DNS"));
    case RouteKind::SystemDns:
        return catalog.text(translatable("tools-feature", "System DNS (direct)"));
    }
    Q_UNREACHABLE_RETURN({});
}

QList<Detail> routeDetails(const Route &route, const Catalog &catalog) {
    QList<Detail> details;
    if (route.range)
        details << Detail{catalog.text(translatable("tools-feature", "Routed range: %(range)s"),
                                       {{u"range"_s, *route.range}})};
    if (route.rule)
        details << Detail{catalog.text(translatable("tools-feature", "Rule: %(rule)s"),
                                       {{u"rule"_s, *route.rule}})};
    if (route.suffix && route.blockReason != BlockReason::SplitDnsUnavailable)
        details << Detail{catalog.text(translatable("tools-feature", "Split DNS: %(domain)s"),
                                       {{u"domain"_s, networks::withoutFinalDot(*route.suffix)}})};
    if (route.relay)
        details << Detail{catalog.text(route.kind == RouteKind::WireGuard
                                           ? translatable("tools-feature", "Via Mullvad: %(relay)s")
                                           : translatable("tools-feature", "Relay: %(relay)s"),
                                       {{u"relay"_s, *route.relay}})};
    if (route.kind == RouteKind::Unknown) {
        details << Detail{
            catalog.text(translatable("tools-feature", "The device did not report the route."))};
    } else if (route.kind != RouteKind::Blocked) {
        details << Detail{interfaceText(route, catalog)};
    } else if (const QString reason = blockReasonText(route, catalog); !reason.isEmpty()) {
        details << Detail{.text = reason, .isError = true};
    }
    return details;
}

QString routeIcon(RouteKind kind) {
    switch (kind) {
    case RouteKind::WireGuard:
    case RouteKind::Mullvad:
    case RouteKind::MullvadDns:
        return u"vpn-key"_s;
    case RouteKind::Local:
        return u"wifi"_s;
    case RouteKind::Direct:
    case RouteKind::SystemDns:
        return u"language"_s;
    case RouteKind::Blocked:
        return u"block"_s;
    case RouteKind::Unknown:
        return u"device-hub"_s;
    }
    Q_UNREACHABLE_RETURN({});
}

QString dnsFamilyText(bool ipv6, const Catalog &catalog) {
    return catalog.text(ipv6 ? translatable("tools-feature", "AAAA (IPv6)")
                             : translatable("tools-feature", "A (IPv4)"));
}

QString dnsServerText(const DnsRoute &route, const Catalog &catalog) {
    if (route.server)
        return *route.server;
    return catalog.text(route.route.kind == RouteKind::Blocked
                            ? translatable("tools-feature", "None - no query sent")
                            : translatable("tools-feature", "Not reported"));
}

QString dnsStatusText(const DnsAnswer &answer, const Catalog &catalog) {
    if (!answer.responseCode) {
        if (answer.outcome == networks::DnsOutcome::Blocked)
            return catalog.text(translatable("tools-feature", "Blocked"));
        if (answer.outcome == networks::DnsOutcome::Timeout)
            return catalog.text(translatable("tools-feature", "Timeout"));
        return dnsUnavailableText(catalog);
    }
    // These names are the same in every language.
    switch (*answer.responseCode) {
    case 0:
        return u"NOERROR"_s;
    case 2:
        return u"SERVFAIL"_s;
    case 3:
        return u"NXDOMAIN"_s;
    case 5:
        return u"REFUSED"_s;
    default:
        return catalog.text(translatable("tools-feature", "DNS response code %(code)d"),
                            {{u"code"_s, *answer.responseCode}});
    }
}

QString dnsUnavailableText(const Catalog &catalog) {
    return catalog.text(translatable("tools-feature", "DNS check unavailable."));
}

QString dnsStatusDetail(const DnsAnswer &answer, const Catalog &catalog) {
    if (answer.route.blockReason == BlockReason::SplitDnsUnavailable)
        return catalog.text(translatable("tools-feature", "No route to the split DNS server."));
    if (answer.route.blockReason == BlockReason::PrivateDns)
        return encryptedDnsText(catalog);
    if (answer.responseCode == 3u)
        return catalog.text(translatable("tools-feature", "Domain not found."));
    if (answer.responseCode == 2u)
        return catalog.text(translatable("tools-feature", "The server could not answer."));
    if (answer.outcome == networks::DnsOutcome::Timeout)
        return catalog.text(translatable("tools-feature", "No reply from the server."));
    return {};
}

QString toolUnsupportedText(const Catalog &catalog) {
    return catalog.text(
        translatable("tools-feature", "This is not available in this version yet."));
}

QString millisecondsText(double milliseconds, const Catalog &catalog) {
    const QLocale locale = catalog.locale();
    // At most one digit behind the point, and none for a whole number.
    const double rounded = std::round(milliseconds * 10) / 10;
    const int digits = rounded == std::floor(rounded) ? 0 : 1;
    return catalog.text(translatable("tools-feature", "%(number)s ms"),
                        {{u"number"_s, locale.toString(rounded, 'f', digits)}});
}

QString pingMessageText(PingMessage message, const QString &reason, const Catalog &catalog) {
    switch (message) {
    case PingMessage::LookupFailed:
        return catalog.text(translatable("tools-feature", "Could not resolve the hostname."));
    case PingMessage::EncryptedDns:
        return catalog.text(translatable(
            "tools-feature", "The system requires encrypted DNS. Enter an IP address to ping."));
    case PingMessage::UnknownName:
        return catalog.text(
            translatable("tools-feature", "The DNS server doesn’t know this name."));
    case PingMessage::NoAddress:
        return catalog.text(translatable("tools-feature", "This name has no address."));
    case PingMessage::NoAnswer:
        return catalog.text(translatable("tools-feature", "The DNS server did not answer."));
    case PingMessage::AlwaysChanging:
        return catalog.text(translatable("tools-feature", "The network changes all the time."));
    case PingMessage::NotInstalled:
        return catalog.text(translatable("tools-feature", "The program “ping” is not installed."));
    case PingMessage::NotStarted:
        return catalog.text(
            translatable("tools-feature", "The program “ping” can’t be started: %(reason)s"),
            {{u"reason"_s, reason}});
    case PingMessage::Unsupported:
        return toolUnsupportedText(catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

Detail pingProbeText(const PingProbe &probe, const Catalog &catalog) {
    switch (probe.outcome) {
    case ProbeOutcome::Reply:
        return {.text = millisecondsText(probe.latencyMs.value_or(0), catalog)};
    case ProbeOutcome::Timeout:
        return {.text = catalog.text(translatable("tools-feature", "Timeout")), .isError = true};
    // The last two end the ping, and its message says why.
    case ProbeOutcome::Unreachable:
    case ProbeOutcome::NotInstalled:
    case ProbeOutcome::NotStarted:
        return {.text = catalog.text(translatable("tools-feature", "Unreachable")),
                .isError = true};
    }
    Q_UNREACHABLE_RETURN({});
}

QString routeChangeText(const RouteChange &change, const Catalog &catalog) {
    return catalog.text(translatable("tools-feature", "The network changed: %(route)s"),
                        {{u"route"_s, routeTitle(change.route, catalog)}});
}

QString pingLeftOutText(int count, const Catalog &catalog) {
    return count == 0
               ? QString()
               : catalog.plural(translatablePlural(
                                    "tools-feature",
                                    "%(count)d more sent while the network changed, not counted",
                                    "%(count)d more sent while the network changed, not counted"),
                                count, {{u"count"_s, count}});
}

QString pingCountsText(const PingSummary &summary, const Catalog &catalog) {
    if (!summary.lossPercent)
        return catalog.text(translatable("tools-feature", "0 sent"));
    return catalog.text(
        translatable("tools-feature", "%(sent)d sent / %(received)d received / %(loss)d%% loss"),
        {{u"sent"_s, summary.sent},
         {u"received"_s, summary.received},
         {u"loss"_s, *summary.lossPercent}});
}

QString pingAverageText(const PingSummary &summary, const Catalog &catalog) {
    if (summary.averageMs)
        return catalog.text(translatable("tools-feature", "avg %(time)s"),
                            {{u"time"_s, millisecondsText(*summary.averageMs, catalog)}});
    return summary.lossPercent ? catalog.text(translatable("tools-feature", "No replies"))
                               : QString();
}

} // namespace krtek::tools
