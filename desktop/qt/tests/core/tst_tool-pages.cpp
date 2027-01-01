// SPDX-License-Identifier: GPL-3.0-or-later
// "should run the tools and show unsupported ones as normal" of
// test/unit/private-networks/hooks.spec.ts, and the rows of both pages.
#include "tools/tool-pages.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::tools;
using networks::DnsAnswer;
using networks::Route;
using networks::RouteKind;
using networks::Supported;

namespace {

const Catalog catalog;
const QString unsupported = u"This is not available in this version yet."_s;
const PingProbe reply{.outcome = ProbeOutcome::Reply, .wasSent = true, .latencyMs = 14.2};

} // namespace

class ToolPagesTest : public QObject {
    Q_OBJECT

private slots:
    void showsAPing() {
        PingState state{.text = u"x"_s, .isRunning = true};
        QCOMPARE(pingPage({}, Supported::Yes, catalog).routeNote, u"No probe yet"_s);
        auto page = pingPage(state, Supported::Unknown, catalog);
        QCOMPARE(page.routeNote, u"Finding route..."_s);
        QVERIFY(page.isAvailable && !page.hasResults);
        QVERIFY(pingRouteRows(state, catalog).isEmpty());

        state.destination = u"192.168.1.20"_s;
        state.route = Route{.kind = RouteKind::Direct, .interfaceName = u"eth0"_s};
        state.probes = {reply, {.outcome = ProbeOutcome::Timeout, .wasSent = true}};
        page = pingPage(state, Supported::Yes, catalog);
        QVERIFY(page.hasResults);
        QCOMPARE(page.counts, QString());
        QCOMPARE(page.firstRoute, QString());
        QCOMPARE(probeRows(state, catalog),
                 (QList<ProbeRow>{{u"1"_s, u"seq=1"_s, u"14.2 ms"_s, false},
                                  {u"2"_s, u"seq=2"_s, u"Timeout"_s, true}}));
        // Where the network changed, in its place between the packets.
        PingState changed = state;
        changed.changes = {{.route = {.kind = RouteKind::WireGuard}, .after = 1}};
        changed.leftOut = 1;
        changed.firstRoute = state.route;
        QCOMPARE(pingPage(changed, Supported::Yes, catalog).firstRoute, u"Direct (no VPN)"_s);
        QVERIFY(pingPage(changed, Supported::Yes, catalog).hasRouteChanged);
        const auto rows = probeRows(changed, catalog);
        QCOMPARE(rows.size(), 3);
        QCOMPARE(rows[1],
                 (ProbeRow{u"change 0"_s, {}, u"The network changed: WireGuard tunnel"_s, false}));
        QCOMPARE(rows[2].number, u"seq=2"_s);
        changed.isRunning = false;
        QCOMPARE(pingPage(changed, Supported::Yes, catalog).leftOut,
                 u"1 more sent while the network changed, not counted"_s);

        const auto route = pingRouteRows(state, catalog).first();
        QCOMPARE(route.iconName, u"language"_s);
        QCOMPARE(route.details, QVariantList{QVariant::fromValue(Detail{u"eth0"_s, false})});

        state.isRunning = false;
        page = pingPage(state, Supported::Yes, catalog);
        QCOMPARE(page.counts, u"2 sent / 1 received / 50% loss"_s);
        QCOMPARE(page.average, u"avg 14.2 ms"_s);
    }

    // Its space is there before the first packet, but not where none will come.
    void hasRoomForTheFirstRouteWhilePacketsCanCome() {
        PingState state{.isRunning = true, .destination = u"192.168.1.20"_s};
        state.route = state.firstRoute = Route{.kind = RouteKind::Local};
        auto page = pingPage(state, Supported::Yes, catalog);
        QCOMPARE(page.firstRoute, u"Local network (direct)"_s);
        QVERIFY(!page.hasRouteChanged);
        state.probes = {reply};
        state.isRunning = false;
        QVERIFY(!pingPage(state, Supported::Yes, catalog).firstRoute.isEmpty());
        state.probes.clear();
        QCOMPARE(pingPage(state, Supported::Yes, catalog).firstRoute, QString());
    }

    void tellsScreenReadersOfAPingWhatIsNew() {
        PingState state;
        QCOMPARE(pingPage(state, Supported::Yes, catalog).spoken, QString());
        QCOMPARE(pingPage(state, Supported::No, catalog).spoken,
                 u"This is not available in this version yet."_s);
        state.isRunning = true;
        QCOMPARE(pingPage(state, Supported::Yes, catalog).spoken, u"Finding route..."_s);
        state.destination = u"192.168.1.20"_s;
        state.route = Route{.kind = RouteKind::Direct, .interfaceName = u"eth0"_s};
        const QString route = pingPage(state, Supported::Yes, catalog).spoken;
        QCOMPARE(route, pingRouteRows(state, catalog).first().title + u"\neth0"_s);
        // Not after each reply.
        state.probes = {reply};
        QCOMPARE(pingPage(state, Supported::Yes, catalog).spoken, route);
        state.isRunning = false;
        QCOMPARE(pingPage(state, Supported::Yes, catalog).spoken,
                 u"1 sent / 1 received / 0% loss\navg 14.2 ms"_s);
    }

    void tellsScreenReadersTheAnswers() {
        DnsCheckState state{.isRunning = true};
        QCOMPARE(dnsCheckPage({}, Supported::Yes, catalog).spoken, QString());
        QCOMPARE(dnsCheckPage(state, Supported::Yes, catalog).spoken, u"Finding route..."_s);
        state.isRunning = false;
        state.answers = QList{networks::DnsAnswer{
            .outcome = networks::DnsOutcome::Response,
            .responseCode = 0u,
            .addresses = {u"192.0.2.10"_s},
            .server = u"192.168.1.1"_s,
            .route = {.kind = RouteKind::SystemDns, .interfaceName = u"eth0"_s}}};
        const QString spoken = dnsCheckPage(state, Supported::Yes, catalog).spoken;
        QVERIFY2(spoken.contains(u"eth0\nDNS server used\n192.168.1.1\nA (IPv4)\nNOERROR\n"
                                 "192.0.2.10"_s),
                 qPrintable(spoken));
        QCOMPARE(dnsCheckPage(state, Supported::No, catalog).spoken,
                 u"This is not available in this version yet."_s);
        state.answers = QList<networks::DnsAnswer>();
        QCOMPARE(dnsCheckPage(state, Supported::Yes, catalog).spoken, u"DNS check unavailable."_s);
    }

    void showsWhyNothingWasSent() {
        const PingState blocked{.destination = u"192.168.1.20"_s,
                                .route = Route{.kind = RouteKind::Blocked,
                                               .blockReason = networks::BlockReason::WireGuardOff}};
        QCOMPARE(pingPage(blocked, Supported::Yes, catalog).counts, u"0 sent"_s);
        QCOMPARE(pingPage(blocked, Supported::Yes, catalog).spoken,
                 u"Blocked\nNothing sent. WireGuard is off.\n0 sent"_s);
        const auto row = pingRouteRows(blocked, catalog).first();
        QVERIFY(row.isBlocked);
        QCOMPARE(row.title, u"Blocked"_s);
        QCOMPARE(row.details, QVariantList{QVariant::fromValue(
                                  Detail{u"Nothing sent. WireGuard is off."_s, true})});
        const auto failed =
            pingPage({.message = PingMessage::LookupFailed}, Supported::Yes, catalog);
        QVERIFY(failed.hasResults);
        QCOMPARE(failed.message, u"Could not resolve the hostname."_s);
        QCOMPARE(failed.counts, QString());
        const auto unknown = pingPage(blocked, Supported::No, catalog);
        QVERIFY(!unknown.isAvailable && !unknown.hasResults);
        QCOMPARE(unknown.routeNote, unsupported);
    }

    void showsAnswers() {
        const DnsAnswer ipv4{.outcome = networks::DnsOutcome::Response,
                             .responseCode = 0,
                             .addresses = {u"192.0.2.10"_s},
                             .latencyMs = 12,
                             .server = u"192.0.2.53"_s,
                             .route = {.kind = RouteKind::SystemDns}};
        DnsAnswer ipv6 = ipv4;
        ipv6.ipv6 = true;
        ipv6.addresses.clear();
        DnsCheckState state{.answers = QList{ipv4, ipv6}};
        const auto page = dnsCheckPage(state, Supported::Yes, catalog);
        QVERIFY(page.hasAnswers && page.errorText.isEmpty());
        QCOMPARE(page.latency, u"12 ms"_s);
        const auto rows = answerRows(state, catalog);
        QCOMPARE(
            rows[0],
            (AnswerRow{u"0"_s, u"A (IPv4)"_s, u"NOERROR"_s, true, {}, {u"192.0.2.10"_s}, false}));
        QVERIFY(rows[1].isEmpty);
        QCOMPARE(dnsRouteRows(state, catalog).size(), 1);
        QCOMPARE(dnsRouteRows(state, catalog).first().family, QString());
        QCOMPARE(dnsRouteRows(state, catalog).first().server, u"192.0.2.53"_s);
        ipv6.route = {.kind = RouteKind::Blocked};
        ipv6.server.reset();
        state.answers = QList{ipv4, ipv6};
        const auto routes = dnsRouteRows(state, catalog);
        QCOMPARE(routes[1].family, u"AAAA (IPv6)"_s);
        QCOMPARE(routes[1].server, u"None - no query sent"_s);
        QVERIFY(routes[0].isServerKnown && !routes[1].isServerKnown);
        QVERIFY(routes[0].key != routes[1].key);
    }

    void saysWhenThereAreNoAnswers() {
        DnsCheckState state{.answers = QList<DnsAnswer>(), .error = networks::ToolError::Failed};
        QCOMPARE(dnsCheckPage(state, Supported::Yes, catalog).errorText,
                 u"DNS check unavailable."_s);
        state.error = networks::ToolError::Unsupported;
        QCOMPARE(dnsCheckPage(state, Supported::Unknown, catalog).errorText, unsupported);
        const auto page = dnsCheckPage(state, Supported::No, catalog);
        QVERIFY(!page.isAvailable && !page.hasAnswers);
        QCOMPARE(page.routeNote, unsupported);
    }
};

QTEST_GUILESS_MAIN(ToolPagesTest)
#include "tst_tool-pages.moc"
