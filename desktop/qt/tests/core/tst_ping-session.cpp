// SPDX-License-Identifier: GPL-3.0-or-later
// "Ping" of test/unit/private-networks/sessions.spec.ts, and so Android's ToolsViewModelTest.
#include "fake-tool-calls.h"
#include "tools/ping-session.h"
#include "tools/tool-pages.h"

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

Route on(qint64 network) {
    return {.kind = RouteKind::Direct, .networkHandle = network};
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

    // These are from `Pings` in mullvad-cli/src/cmds/tools.rs.
    void goesOnOverAnotherNetwork() {
        // The first one is for the page. Then one before and one after each packet: the network changes before
        // the second one, and while the third one is on its way. That one doesn't count.
        QList<qint64> looks{1, 1, 1, 2, 2, 2, 3};
        m_calls.route = [&looks] {
            return on(looks.size() > 1 ? looks.takeFirst() : looks.first());
        };
        PingSession session(m_calls);
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().probes, QList<PingProbe>(4, reply));
        QCOMPARE(session.state().changes,
                 (QList<RouteChange>{{.route = on(2), .after = 1}, {.route = on(3), .after = 2}}));
        QCOMPARE(session.state().route, on(3));
        QCOMPARE(session.state().firstRoute, on(1));
        QCOMPARE(session.state().leftOut, 1);
        QCOMPARE(m_calls.pinged.size(), 5);
        QVERIFY(!session.state().message);
    }

    void sendsNothingWhileTheWayIsBlocked() {
        const Route blocked{.kind = RouteKind::Blocked,
                            .blockReason = BlockReason::WireGuardUnavailable};
        QList<Route> looks{on(1), on(1), on(1), blocked, blocked, blocked, on(1)};
        m_calls.route = [&looks] { return looks.size() > 1 ? looks.takeFirst() : looks.first(); };
        PingSession session(m_calls, std::chrono::milliseconds(1));
        run(session, u"192.0.2.10"_s);
        QCOMPARE(m_calls.pinged.size(), 4);
        QCOMPARE(session.state().probes.size(), 4);
        QCOMPARE(session.state().changes, (QList<RouteChange>{{.route = blocked, .after = 1},
                                                              {.route = on(1), .after = 1}}));
    }

    void doesNotWaitForever() {
        const Route blocked{.kind = RouteKind::Blocked};
        int looks = 0;
        m_calls.route = [&looks, &blocked] { return ++looks < 2 ? on(1) : blocked; };
        PingSession session(m_calls, std::chrono::milliseconds(1));
        run(session, u"192.0.2.10"_s);
        // The route says why nothing was sent.
        QCOMPARE(session.state().route, blocked);
        QCOMPARE(m_calls.pinged, QStringList());
        QCOMPARE(looks, 62);
        // Nor does it go on when every packet meets another network.
        looks = 0;
        m_calls.route = [&looks] { return on(++looks); };
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().message, PingMessage::AlwaysChanging);
        QCOMPARE(session.state().leftOut, 61);
        QVERIFY(session.state().probes.isEmpty());
    }

    // A question that failed says nothing about the route, so nothing is sent before there is an answer.
    void looksAgainWhenTheRouteCanNotBeRead() {
        int reads = 0;
        m_calls.route = [&reads]() -> FakeToolCalls::RouteAnswer {
            if (++reads == 2 || reads == 3)
                return ToolError::Failed;
            return on(1);
        };
        PingSession session(m_calls, std::chrono::milliseconds(1));
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().probes.size(), 4);
        QCOMPARE(m_calls.pinged.size(), 4);
        QVERIFY(session.state().changes.isEmpty());
    }

    // Not the way that was read before, as if nothing were wrong with it.
    void saysThatNobodyKnowsTheRouteWhenItCanNotBeReadAnyMore() {
        int reads = 0;
        m_calls.route = [&reads]() -> FakeToolCalls::RouteAnswer {
            return ++reads < 2 ? FakeToolCalls::RouteAnswer(on(1)) : ToolError::Failed;
        };
        PingSession session(m_calls, std::chrono::milliseconds(1));
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().route, Route());
        QCOMPARE(m_calls.pinged, QStringList());
        const auto spoken = pingPage(session.state(), networks::Supported::Yes, Catalog()).spoken;
        QVERIFY(spoken.contains(u"Route unknown"_s) && spoken.contains(u"0 sent"_s));
    }

    void saysWhenTheProgramCanNotBeStarted() {
        PingSession session(m_calls);
        m_calls.probe = [] { return PingProbe{.outcome = ProbeOutcome::NotInstalled}; };
        run(session, u"192.0.2.10"_s);
        QCOMPARE(session.state().message, PingMessage::NotInstalled);
        QCOMPARE(m_calls.pinged.size(), 1);
        m_calls.probe = [] {
            return PingProbe{.outcome = ProbeOutcome::NotStarted, .reason = u"on purpose"_s};
        };
        session.edit(u"192.0.2.11"_s);
        run(session, u"192.0.2.11"_s);
        QCOMPARE(session.state().message, PingMessage::NotStarted);
        QCOMPARE(session.state().reason, u"on purpose"_s);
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

    // From "a_name_without_an_address_says_why" in mullvad-cli/src/cmds/tools.rs.
    void saysWhyANameHasNoAddress() {
        using enum networks::DnsOutcome;
        const DnsAnswer timeout{.outcome = Timeout};
        QCOMPARE(unresolvedMessage({answerWith({}, 3), answerWith({}, 3)}),
                 PingMessage::UnknownName);
        QCOMPARE(unresolvedMessage({timeout, answerWith({})}), PingMessage::NoAnswer);
        QCOMPARE(unresolvedMessage({answerWith({}), answerWith({})}), PingMessage::NoAddress);
        QCOMPARE(unresolvedMessage({timeout, timeout}), PingMessage::NoAnswer);
        QCOMPARE(unresolvedMessage({DnsAnswer{.outcome = Unavailable}}), PingMessage::LookupFailed);
        QCOMPARE(unresolvedMessage({answerWith({}, 2)}), PingMessage::LookupFailed);
        QCOMPARE(unresolvedMessage({}), PingMessage::LookupFailed);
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
