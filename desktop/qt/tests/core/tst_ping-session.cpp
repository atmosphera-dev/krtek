// SPDX-License-Identifier: GPL-3.0-or-later
// "Ping" of test/unit/private-networks/sessions.spec.ts, and so Android's ToolsViewModelTest.
#include "fake-tool-calls.h"
#include "tools/ping-session.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::tools;
using networks::BlockReason;
using networks::DnsAnswer;
using networks::Route;
using networks::RouteKind;
using networks::ToolError;

namespace {

const PingProbe reply{.outcome = ProbeOutcome::Reply, .wasSent = true, .latencyMs = 14.2};

DnsAnswer answerWith(const QStringList &addresses, std::optional<uint> code = 0) {
    return {.outcome = networks::DnsOutcome::Response,
            .responseCode = code,
            .addresses = addresses,
            .route = {.kind = RouteKind::SystemDns}};
}

// Answers the packet on its way when it has to stop, as the app does.
struct AnsweringCalls : FakeToolCalls {
    void stopPing() override {
        FakeToolCalls::stopPing();
        // The answer can lead to the next packet.
        QPromise<PingProbe> promise = std::move(openProbe);
        settle(promise, PingProbe());
    }
};

} // namespace

class PingSessionTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_calls = FakeToolCalls();
        m_calls.route = [] { return Route{.kind = RouteKind::Direct}; };
        m_calls.probe = [] { return reply; };
    }

    void takesAddressesAndNamesWithoutLookingThemUp() {
        QCOMPARE(readPingTarget(u" 10.4.200.1 "_s), PingTarget{.address = u"10.4.200.1"_s});
        QCOMPARE(readPingTarget(u"::1"_s), PingTarget{.address = u"::1"_s});
        QCOMPARE(readPingTarget(u"Nas.Home."_s), PingTarget{.domain = u"nas.home"_s});
        for (const QString &invalid : {QString(), u"--help"_s, u"a b"_s, u"example.com:53"_s,
                                       u"https://example.com"_s, u"a..b"_s, u".home"_s})
            QVERIFY2(!readPingTarget(invalid), qPrintable(invalid));
    }

    void pingsFourTimesAndForgetsWhenTheTextChanges() {
        PingSession session(m_calls);
        run(session, u"192.0.2.10"_s);
        QCOMPARE(m_calls.domains, QStringList());
        QCOMPARE(m_calls.pinged, QStringList(4, u"192.0.2.10"_s));
        QCOMPARE(session.state().destination, u"192.0.2.10"_s);
        QCOMPARE(session.state().probes, QList<PingProbe>(4, reply));
        QVERIFY(!session.state().message);
        session.edit(u"192.0.2.20"_s);
        QVERIFY(session.state().probes.isEmpty());
        QVERIFY(!session.state().route);
        QVERIFY(!session.state().destination);
    }

    void refusesWhatIsNoTarget() {
        PingSession session(m_calls);
        session.edit(u"--help"_s);
        session.start();
        QVERIFY(session.state().isInvalid);
        QVERIFY(!session.state().isRunning);
        session.edit(u"--hel"_s);
        QVERIFY(!session.state().isInvalid);
        QCOMPARE(m_calls.pinged, QStringList());
    }

    void sendsNothingToABlockedAddress() {
        const Route blocked{.kind = RouteKind::Blocked, .blockReason = BlockReason::WireGuardOff};
        m_calls.route = [&] { return blocked; };
        PingSession session(m_calls);
        run(session, u"192.168.1.20"_s);
        QCOMPARE(session.state().route, blocked);
        QCOMPARE(session.state().destination, u"192.168.1.20"_s);
        QCOMPARE(m_calls.pinged, QStringList());
    }

    void sendsNothingWhenTheServiceCanNotTellTheRoute() {
        m_calls.route = [] { return ToolError::Unsupported; };
        m_calls.dns = [] { return ToolError::Unsupported; };
        PingSession session(m_calls);
        for (const QString &target : {u"192.168.1.20"_s, u"nas.home"_s}) {
            run(session, target);
            QCOMPARE(session.state().message, PingMessage::Unsupported);
            QVERIFY(!session.state().destination);
        }
        QCOMPARE(m_calls.pinged, QStringList());
    }

    void stopsWhenTheRouteChangesAndKeepsTheRepliesFromBefore() {
        int reads = 0;
        m_calls.route = [&reads] {
            return Route{.kind = RouteKind::Direct, .networkHandle = ++reads < 5 ? 0 : 7};
        };
        PingSession session(m_calls);
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().probes, QList{reply});
        QCOMPARE(session.state().message, PingMessage::NetworkChanged);
    }

    // A failed question is an unknown route, not the one from before.
    void stopsWhenTheRouteCanNotBeReadAnyMore() {
        int reads = 0;
        m_calls.route = [&reads]() -> FakeToolCalls::RouteAnswer {
            if (++reads < 3)
                return Route{.kind = RouteKind::Direct};
            return reads == 3 ? ToolError::Failed : ToolError::Unsupported;
        };
        PingSession session(m_calls);
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().message, PingMessage::NetworkChanged);
        QVERIFY(session.state().probes.isEmpty());
    }

    void keepsTheRepliesWhenItIsStopped() {
        m_calls.probe = [this]() -> std::optional<PingProbe> {
            return m_calls.pinged.size() == 1 ? std::optional(reply) : std::nullopt;
        };
        PingSession session(m_calls);
        session.edit(u"192.0.2.10"_s);
        session.start();
        QTRY_COMPARE(m_calls.pinged.size(), 2);
        // The text belongs to what is running.
        session.edit(u"other"_s);
        QCOMPARE(session.state().text, u"192.0.2.10"_s);
        session.stop();
        QCOMPARE(m_calls.stops, 1);
        QVERIFY(!session.state().isRunning);
        settle(m_calls.openProbe, reply);
        QCoreApplication::processEvents();
        QCOMPARE(session.state().probes, QList{reply});
        QCOMPARE(m_calls.pinged.size(), 2);
    }

    void endsWithItsPage() {
        m_calls.probe = [] { return std::nullopt; };
        auto session = std::make_unique<PingSession>(m_calls);
        session->edit(u"192.0.2.10"_s);
        session->start();
        QTRY_COMPARE(m_calls.pinged.size(), 1);
        session.reset();
        QCOMPARE(m_calls.stops, 1);
        settle(m_calls.openProbe, reply);
        QCoreApplication::processEvents();
        QCOMPARE(m_calls.pinged.size(), 1);
    }

    void sendsNothingMoreWhileItsPageGoes() {
        AnsweringCalls calls;
        calls.probe = [] { return std::nullopt; };
        auto session = std::make_unique<PingSession>(calls);
        session->edit(u"192.0.2.10"_s);
        session->start();
        QTRY_COMPARE(calls.pinged.size(), 1);
        session.reset();
        QTest::qWait(50);
        QCOMPARE(calls.pinged.size(), 1);
    }

    // Whoever hears of a change can stop it right away.
    void sendsNothingMoreWhenItIsStoppedByAChange() {
        for (const int changes : {1, 2, 3}) {
            PingSession session(m_calls);
            m_calls.pinged.clear();
            session.edit(u"192.0.2.10"_s);
            int heard = 0;
            connect(&session, &PingSession::changed, &session, [&] {
                if (++heard == changes)
                    session.stop();
            });
            session.start();
            QTRY_VERIFY(!session.state().isRunning && heard >= changes);
            QTest::qWait(50);
            // It starts, then it has the route, then the first reply.
            QCOMPARE(m_calls.pinged.size(), changes == 3 ? 1 : 0);
        }
    }

    void looksUpANameFirst() {
        m_calls.dns = [] { return QList{answerWith({u"192.0.2.10"_s})}; };
        PingSession session(m_calls);
        run(session, u"Nas.Home"_s);
        QCOMPARE(m_calls.domains, QStringList{u"nas.home"_s});
        QCOMPARE(session.state().destination, u"192.0.2.10"_s);
        QCOMPARE(m_calls.pinged.size(), 4);
    }

    void explainsANameThatHasNoAddress() {
        PingSession session(m_calls);
        run(session, u"nas.home"_s);
        QCOMPARE(session.state().message, PingMessage::LookupFailed);
        m_calls.dns = [] {
            return QList{DnsAnswer{
                .outcome = networks::DnsOutcome::Blocked,
                .route = {.kind = RouteKind::Blocked, .blockReason = BlockReason::PrivateDns}}};
        };
        run(session, u"nas.home"_s);
        QCOMPARE(session.state().message, PingMessage::EncryptedDns);
        QCOMPARE(m_calls.pinged, QStringList());
    }

    void usesTheFirstSuccessfulAnswer() {
        const auto ipv6 = answerWith({u"2001:DB8::1"_s});
        QCOMPARE(addressToPing({answerWith({u"192.0.2.10"_s}), ipv6}), u"192.0.2.10"_s);
        QCOMPARE(addressToPing({answerWith({u"192.0.2.10"_s}, 2), ipv6}), u"2001:db8::1"_s);
        DnsAnswer blocked = answerWith({u"192.0.2.10"_s});
        blocked.outcome = networks::DnsOutcome::Blocked;
        QVERIFY(!addressToPing({blocked}));
    }

    void countsOnlyWhatWasSent() {
        const PingProbe timeout{.outcome = ProbeOutcome::Timeout, .wasSent = true};
        const PingProbe unreachable;
        QCOMPARE(summarizeProbes({reply, timeout, unreachable}),
                 (PingSummary{.sent = 2, .received = 1, .lossPercent = 50, .averageMs = 14.2}));
        QCOMPARE(summarizeProbes({unreachable}), PingSummary());
        QCOMPARE(summarizeProbes({timeout}), (PingSummary{.sent = 1, .lossPercent = 100}));
    }

private:
    static void run(PingSession &session, const QString &target) {
        session.edit(target);
        session.start();
        QTRY_VERIFY(!session.state().isRunning);
    }

    FakeToolCalls m_calls;
};

QTEST_GUILESS_MAIN(PingSessionTest)
#include "tst_ping-session.moc"
