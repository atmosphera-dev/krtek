// SPDX-License-Identifier: GPL-3.0-or-later
// "Tool texts" of test/unit/private-networks/texts.spec.ts, and tools-route-icon.spec.ts.
#include "tools/tool-texts.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::tools;
using networks::BlockReason;
using networks::DnsAnswer;
using networks::DnsOutcome;
using networks::Route;
using networks::RouteKind;

namespace {

const Catalog catalog;

QStringList detailTexts(const Route &route) {
    QStringList texts;
    for (const Detail &detail : routeDetails(route, catalog))
        texts << (detail.isError ? u"! "_s : QString()) + detail.text;
    return texts;
}

} // namespace

class ToolTextsTest : public QObject {
    Q_OBJECT

private slots:
    void showsHowTrafficLeftAsInTheMocks() {
        Route route{.kind = RouteKind::WireGuard,
                    .range = u"192.168.0.0/16"_s,
                    .interfaceName = u"wlp2s0"_s,
                    .wifiName = u"Hotel guest"_s,
                    .transport = u"wifi"_s};
        QCOMPARE(routeTitle(route, catalog), u"WireGuard tunnel"_s);
        QCOMPARE(detailTexts(route), (QStringList{u"Routed range: 192.168.0.0/16"_s,
                                                  u"Wi-Fi: Hotel guest (wlp2s0)"_s}));
        route.relay = u"se-got-wg-001"_s;
        QCOMPARE(detailTexts(route)[1], u"Via Mullvad: se-got-wg-001"_s);
        route.relay.reset();
        route.kind = RouteKind::Blocked;
        route.blockReason = BlockReason::WireGuardOff;
        QCOMPARE(detailTexts(route), (QStringList{u"Routed range: 192.168.0.0/16"_s,
                                                  u"! Nothing sent. WireGuard is off."_s}));
        route.blockReason = BlockReason::NotInAllowedIps;
        QCOMPARE(detailTexts(route).last(),
                 u"! Nothing sent. Not in the Allowed IPs of the tunnel."_s);
        route.blockReason = BlockReason::Unspecified;
        QCOMPARE(detailTexts(route).size(), 1);
        QCOMPARE(detailTexts({.kind = RouteKind::Direct,
                              .suffix = u"home.arpa."_s,
                              .interfaceName = u"enp3s0"_s,
                              .transport = u"ethernet"_s}),
                 (QStringList{u"Split DNS: home.arpa"_s, u"Ethernet: enp3s0"_s}));
        QCOMPARE(detailTexts({.kind = RouteKind::Blocked,
                              .blockReason = BlockReason::SplitDnsUnavailable,
                              .suffix = u"home.arpa."_s}),
                 QStringList{u"! Split DNS matched home.arpa. Neither the local network nor "
                             "WireGuard is active."_s});
        QCOMPARE(detailTexts({}), QStringList{u"The device did not report the route."_s});
        QCOMPARE(detailTexts({.kind = RouteKind::Mullvad, .relay = u"x"_s}),
                 (QStringList{u"Relay: x"_s, u"Interface unavailable"_s}));
    }

    void tellsARefusalByTheAppFromOneByTheServer() {
        const Route route{.kind = RouteKind::Blocked,
                          .blockReason = BlockReason::SplitDnsUnavailable};
        DnsAnswer answer{.outcome = DnsOutcome::Response,
                         .responseCode = 2,
                         .route = {.kind = RouteKind::SystemDns}};
        QCOMPARE(dnsStatusText(answer, catalog), u"SERVFAIL"_s);
        QCOMPARE(dnsStatusDetail(answer, catalog), u"The server could not answer."_s);
        QCOMPARE(dnsServerText({.route = route}, catalog), u"None - no query sent"_s);
        QCOMPARE(dnsServerText({.route = answer.route}, catalog), u"Not reported"_s);
        answer.responseCode = 4;
        QCOMPARE(dnsStatusText(answer, catalog), u"DNS response code 4"_s);
        QCOMPARE(dnsStatusDetail(answer, catalog), QString());
        answer.route = route;
        QCOMPARE(dnsStatusDetail(answer, catalog), u"No route to the split DNS server."_s);
        answer.responseCode.reset();
        answer.outcome = DnsOutcome::Blocked;
        QCOMPARE(dnsStatusText(answer, catalog), u"Blocked"_s);
        answer.outcome = DnsOutcome::Timeout;
        QCOMPARE(dnsStatusText(answer, catalog), u"Timeout"_s);
        answer.outcome = DnsOutcome::Unavailable;
        QCOMPARE(dnsStatusText(answer, catalog), u"DNS check unavailable."_s);
    }

    void summarizesAPing() {
        QCOMPARE(millisecondsText(21.64, catalog), u"21.6 ms"_s);
        QCOMPARE(millisecondsText(24, catalog), u"24 ms"_s);
        QCOMPARE(millisecondsText(23.96, catalog), u"24 ms"_s);
        Catalog swedish;
        swedish.setLanguage(u"sv"_s);
        QVERIFY(millisecondsText(14.2, swedish).startsWith(u"14,2"_s));
        QCOMPARE(pingProbeText({ProbeOutcome::Timeout, true, {}}, catalog),
                 (Detail{u"Timeout"_s, true}));
        QCOMPARE(pingProbeText({ProbeOutcome::Reply, true, 3}, catalog),
                 (Detail{u"3 ms"_s, false}));
        const PingSummary summary{.sent = 4, .received = 4, .lossPercent = 0, .averageMs = 22.5};
        QCOMPARE(pingCountsText(summary, catalog), u"4 sent / 4 received / 0% loss"_s);
        QCOMPARE(pingAverageText(summary, catalog), u"avg 22.5 ms"_s);
        QCOMPARE(pingCountsText({}, catalog), u"0 sent"_s);
        QCOMPARE(pingAverageText({}, catalog), QString());
        QCOMPARE(pingAverageText({.sent = 1, .lossPercent = 100}, catalog), u"No replies"_s);
        QCOMPARE(pingMessageText(PingMessage::UnknownName, {}, catalog),
                 u"The DNS server doesn’t know this name."_s);
        QCOMPARE(pingMessageText(PingMessage::NotInstalled, {}, catalog),
                 u"The program “ping” is not installed."_s);
        QCOMPARE(pingMessageText(PingMessage::NotStarted, u"on purpose"_s, catalog),
                 u"The program “ping” can’t be started: on purpose"_s);
        QCOMPARE(routeChangeText({.route = {.kind = RouteKind::WireGuard}}, catalog),
                 u"The network changed: WireGuard tunnel"_s);
        QCOMPARE(pingLeftOutText(0, catalog), QString());
        QCOMPARE(pingLeftOutText(1, catalog),
                 u"1 more sent while the network changed, not counted"_s);
    }

    void hasTheIconsOfAndroid() {
        QCOMPARE(routeIcon(RouteKind::WireGuard), u"vpn-key"_s);
        QCOMPARE(routeIcon(RouteKind::Mullvad), u"vpn-key"_s);
        QCOMPARE(routeIcon(RouteKind::MullvadDns), u"vpn-key"_s);
        QCOMPARE(routeIcon(RouteKind::Local), u"wifi"_s);
        QCOMPARE(routeIcon(RouteKind::Direct), u"language"_s);
        QCOMPARE(routeIcon(RouteKind::SystemDns), u"language"_s);
        QCOMPARE(routeIcon(RouteKind::Blocked), u"block"_s);
        QCOMPARE(routeIcon(RouteKind::Unknown), u"device-hub"_s);
    }
};

QTEST_GUILESS_MAIN(ToolTextsTest)
#include "tst_tool-texts.moc"
