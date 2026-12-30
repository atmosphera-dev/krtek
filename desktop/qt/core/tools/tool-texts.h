// SPDX-License-Identifier: GPL-3.0-or-later
// What the pages for ping and DNS check say. The wording is that of Android.
#pragma once

#include "catalog.h"
#include "tools/dns-check-session.h"
#include "tools/ping-session.h"

namespace krtek::tools {

// A line, and whether it says that something failed.
struct Detail {
    Q_GADGET
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(bool isError MEMBER isError)

public:
    QString text{};
    bool isError = false;

    bool operator==(const Detail &) const = default;
};

QString routeTitle(const networks::Route &route, const Catalog &catalog);
// The lines under the title of a route: what matched, and the network or the reason.
QList<Detail> routeDetails(const networks::Route &route, const Catalog &catalog);
// The same icons as in Android's ToolRouteSection.kt.
QString routeIcon(networks::RouteKind kind);

QString dnsFamilyText(bool ipv6, const Catalog &catalog);
QString dnsServerText(const DnsRoute &route, const Catalog &catalog);
QString dnsStatusText(const networks::DnsAnswer &answer, const Catalog &catalog);
QString dnsUnavailableText(const Catalog &catalog);
// The line that explains a failed answer, or empty.
QString dnsStatusDetail(const networks::DnsAnswer &answer, const Catalog &catalog);

QString toolUnsupportedText(const Catalog &catalog);
QString millisecondsText(double milliseconds, const Catalog &catalog);

// `reason`: with NotStarted.
QString pingMessageText(PingMessage message, const QString &reason, const Catalog &catalog);
QString routeChangeText(const RouteChange &change, const Catalog &catalog);
// About packets that were sent while the network changed. Empty without one.
QString pingLeftOutText(int count, const Catalog &catalog);
Detail pingProbeText(const PingProbe &probe, const Catalog &catalog);
QString pingCountsText(const PingSummary &summary, const Catalog &catalog);
// Empty when nothing was sent.
QString pingAverageText(const PingSummary &summary, const Catalog &catalog);

} // namespace krtek::tools
