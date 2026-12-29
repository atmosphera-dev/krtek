// SPDX-License-Identifier: GPL-3.0-or-later
// "DNS check" of test/unit/private-networks/sessions.spec.ts.
#include "fake-tool-calls.h"
#include "tools/dns-check-session.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::tools;
using networks::DnsAnswer;
using networks::RouteKind;

namespace {

const DnsAnswer ipv4{.outcome = networks::DnsOutcome::Response,
                     .responseCode = 0,
                     .addresses = {u"192.0.2.10"_s},
                     .latencyMs = 1,
                     .server = u"192.0.2.53"_s,
                     .route = {.kind = RouteKind::SystemDns}};

DnsAnswer ipv6With(const networks::Route &route, quint64 latencyMs = 1) {
    DnsAnswer answer = ipv4;
    answer.ipv6 = true;
    answer.route = route;
    answer.latencyMs = latencyMs;
    return answer;
}

} // namespace

class DnsCheckSessionTest : public QObject {
    Q_OBJECT

private slots:
    void asksAgainAfterTheNameChanged() {
        FakeToolCalls calls;
        calls.dns = [] { return QList{ipv4}; };
        DnsCheckSession session(calls);
        session.edit(u"nas.home"_s);
        session.start();
        QTRY_COMPARE(session.state().answers, QList{ipv4});
        session.edit(u"new.home"_s);
        QVERIFY(!session.state().answers);
        session.start();
        QTRY_VERIFY(!session.state().isRunning);
        QCOMPARE(calls.domains, (QStringList{u"nas.home"_s, u"new.home"_s}));
        session.edit(u"10.0.0.1"_s);
        session.start();
        QVERIFY(session.state().isInvalid);
        QCOMPARE(calls.domains.size(), 2);
    }

    void keepsItsTextWhileItWaits() {
        FakeToolCalls calls;
        calls.dns = [] { return std::nullopt; };
        DnsCheckSession session(calls);
        session.edit(u"nas.home"_s);
        session.start();
        session.start();
        session.edit(u"other"_s);
        QCOMPARE(session.state().text, u"nas.home"_s);
        QCOMPARE(calls.domains.size(), 1);
        settle<FakeToolCalls::DnsAnswers>(calls.openDns, networks::ToolError::Unsupported);
        QTRY_VERIFY(!session.state().isRunning);
        QCOMPARE(session.state().answers, QList<DnsAnswer>());
        QCOMPARE(session.state().error, networks::ToolError::Unsupported);
    }

    void showsOneRouteUnlessTheQuestionsWentDifferentWays() {
        const auto viaTunnel = ipv6With({.kind = RouteKind::WireGuard}, 3);
        QCOMPARE(dnsRoutes({ipv4, ipv6With(ipv4.route)}),
                 QList{(DnsRoute{.route = ipv4.route, .server = ipv4.server})});
        const auto routes = dnsRoutes({ipv4, viaTunnel});
        QCOMPARE(routes.size(), 2);
        QCOMPARE(routes[0].ipv6, false);
        QCOMPARE(routes[1].ipv6, true);
        QCOMPARE(dnsLatency({ipv4, viaTunnel}), 3u);
        DnsAnswer unanswered = ipv4;
        unanswered.server.reset();
        QVERIFY(!dnsLatency({unanswered}));
    }
};

QTEST_GUILESS_MAIN(DnsCheckSessionTest)
#include "tst_dns-check-session.moc"
