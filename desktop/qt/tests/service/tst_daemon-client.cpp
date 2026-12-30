// SPDX-License-Identifier: GPL-3.0-or-later
// The connection: made, lost and made again.
#include "client-for-tests.h"

#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;
using namespace krtek;
using namespace krtek::service;

class DaemonClientTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_service = std::make_unique<FakeService>();
        m_client = std::make_unique<DaemonClient>(optionsFor(*m_service));
    }
    void cleanup() {
        m_client.reset();
        m_service.reset();
    }

    void connectsOnceTheServiceIsThere() {
        QSignalSpy closed(m_client.get(), &DaemonClient::closed);
        m_client->open();
        QTRY_VERIFY(closed.size() >= 2); // it goes on trying
        QCOMPARE(closed[0][0].toBool(), false);
        QVERIFY(!m_client->isConnected());
        m_service->start();
        QTRY_VERIFY(answers());
    }

    void refusesAtOnceWithoutAConnection() {
        const auto version = m_client->getCurrentVersion();
        QVERIFY(version.isFinished());
        QCOMPARE(version.result().error().code, StatusCode::NoConnection);
        QCOMPARE(m_client->login(u"1234"_s).result().error(), account::LoginError::Communication);
        QCOMPARE(m_client->setPolicy({}).result().error(), networks::PolicyError::Failed);
        QCOMPARE(m_client->deleteTunnel(1).result().error(), networks::DeleteTunnelError::Failed);
        QCOMPARE(m_client->previewImport("x").result().error().problem,
                 networks::ImportProblem::Unavailable);
        QCOMPARE(m_client->probeSupport(NetworkFeature::Ping).result(),
                 networks::Supported::Unknown);
    }

    void doesNotTalkToASocketOfSomeoneElse() {
        auto options = optionsFor(*m_service);
        options.owner = getuid() + 1;
        DaemonClient client(options);
        QSignalSpy closed(&client, &DaemonClient::closed);
        m_service->start();
        QTest::ignoreMessage(QtWarningMsg, "No connection to the service: The socket belongs to "
                                           "the wrong user");
        client.open();
        QTRY_VERIFY(closed.size() >= 2);
        QCOMPARE(m_service->takeCalls(), QStringList());
    }

    // Each time as systemd stops it, and each second time as in a crash.
    void survivesTwentyRestarts() {
        m_client->open();
        for (int round = 0; round < 20; ++round) {
            m_service->start();
            QTRY_VERIFY(answers());
            const quint64 era = m_client->era();
            if (round % 2)
                m_service->stop();
            else
                m_service->kill();
            QTRY_VERIFY(!m_client->isConnected() || m_client->era() > era);
        }
        m_service->start();
        QTRY_VERIFY(answers());
    }

    void takesTheEndOfTheEventsForTheEndOfTheConnection() {
        connectToService();
        QSignalSpy closed(m_client.get(), &DaemonClient::closed);
        const quint64 era = m_client->era();
        m_service->control(u"end_streams"_s);
        QTRY_COMPARE(closed.size(), 1);
        QCOMPARE(closed[0][0].toBool(), false);
        QTRY_VERIFY(answers());
        QCOMPARE(m_client->era(), era + 1);
    }

    void answersOpenCallsWhenTheConnectionIsLost() {
        connectToService();
        m_service->holdNext(u"GetSettings"_s);
        const auto settings = m_client->getSettings();
        waitForCall(*m_service, u"GetSettings"_s);
        m_service->kill();
        QCOMPARE(waitFor(settings).error().code, StatusCode::NoConnection);
    }

    // A call of the old connection that is answered after the new one is there.
    void hearsNothingFromAFormerConnection() {
        connectToService();
        m_service->takeCalls();
        m_service->holdNext(u"GetCurrentVersion"_s);
        int answersOfTheOldCall = 0;
        m_client->getCurrentVersion().then(this, [&](const Result<QString, CallError> &result) {
            ++answersOfTheOldCall;
            QCOMPARE(result.error().code, StatusCode::NoConnection);
        });
        waitForCall(*m_service, u"GetCurrentVersion"_s);
        m_client->close();
        QCOMPARE(answersOfTheOldCall, 1);
        m_client->open();
        QTRY_VERIFY(answers());
        m_service->release(u"GetCurrentVersion"_s);
        QTRY_VERIFY(answers());
        QCOMPARE(answersOfTheOldCall, 1);
    }

    void givesUpOnAServiceThatDoesNotAnswer() {
        m_service->start();
        m_service->control(u"freeze"_s);
        auto options = optionsFor(*m_service);
        options.answerWithin = 100ms;
        DaemonClient client(options);
        QSignalSpy closed(&client, &DaemonClient::closed);
        client.open();
        QTRY_VERIFY(closed.size() >= 2);
        m_service->control(u"thaw"_s);
        QTRY_VERIFY(client.isConnected() && client.getCurrentVersion().isValid() &&
                    waitFor(client.getCurrentVersion()));
    }

    void givesUpOnAServiceThatStopsAnswering() {
        m_service->start();
        auto options = optionsFor(*m_service);
        options.hangsAfter = 2s;
        options.askEvery = 50ms;
        DaemonClient client(options);
        QSignalSpy closed(&client, &DaemonClient::closed);
        client.open();
        QVERIFY(waitFor(client.getCurrentVersion()));
        // While it answers, it is asked again and again on the same connection.
        qsizetype asked = 0;
        QTRY_VERIFY((asked += m_service->takeCalls().count(u"GetHomeTunnelStatus"_s)) >= 3);
        QCOMPARE(closed.size(), 0);
        QVERIFY(!client.isSilent());

        m_service->control(u"freeze"_s);
        const auto change = client.setLockdownMode(true);
        QTRY_VERIFY_WITH_TIMEOUT(client.isSilent(), 20'000);
        QCOMPARE(closed[0][0].toBool(), false);
        // Nobody claims that it was done.
        QTRY_VERIFY(change.isFinished());
        QCOMPARE(change.result().error().code, StatusCode::NoConnection);

        m_service->control(u"thaw"_s);
        QTRY_VERIFY_WITH_TIMEOUT(waitFor(client.getCurrentVersion()), 20'000);
        QVERIFY(client.isConnected() && !client.isSilent());
    }

    // With many local ranges, on a computer with too much to do. It was taken for one that hangs.
    void staysWithAServiceThatIsSilentBecauseItWorks() {
        QVERIFY(ClientOptions().hangsAfter > 17s); // the longest silence that was measured
        m_service->start();
        auto options = optionsFor(*m_service);
        options.answerWithin = 500ms;
        options.askEvery = 50ms;
        DaemonClient client(options);
        client.open();
        QTRY_VERIFY(client.isConnected() && waitFor(client.getCurrentVersion()));
        QSignalSpy closed(&client, &DaemonClient::closed);
        m_service->control(u"freeze"_s);
        const auto change = client.setLockdownMode(true);
        QTest::qWait(1500); // it is asked meanwhile, and gets more time than a new connection
        QCOMPARE(closed.size(), 0);
        m_service->control(u"thaw"_s);
        QVERIFY(waitFor(change));
        QCOMPARE(closed.size(), 0);
    }

    // The app has started while it works. Other connections are tried, but nobody says that it hangs.
    void addsUpTheSilenceOfNewConnections() {
        m_service->start();
        m_service->control(u"freeze"_s);
        auto options = optionsFor(*m_service);
        options.answerWithin = 100ms;
        options.hangsAfter = 300ms;
        DaemonClient client(options);
        QList<bool> isSilent;
        connect(&client, &DaemonClient::closed, this, [&] { isSilent << client.isSilent(); });
        const QSignalSpy changes(&client, &DaemonClient::silentChanged);
        client.open();
        QTRY_VERIFY(isSilent.size() >= 4);
        QCOMPARE(changes.size(), 1);
        QCOMPARE(isSilent.first(4), (QList{false, false, true, true}));
        m_service->control(u"thaw"_s);
        QTRY_VERIFY(client.isConnected() && waitFor(client.getCurrentVersion()));
        QTRY_VERIFY(!client.isSilent());
        QCOMPARE(changes.size(), 2);
    }

    // As it was seen: some calls are answered by a part that doesn't hang.
    void isNotDeceivedByAPartThatStillAnswers() {
        m_service->start();
        m_service->holdNext(u"GetHomeTunnelStatus"_s, 1000);
        auto options = optionsFor(*m_service);
        options.hangsAfter = 1s;
        options.askEvery = 50ms;
        DaemonClient client(options);
        QSignalSpy closed(&client, &DaemonClient::closed);
        // The log has it once, not with each connection.
        QTest::ignoreMessage(QtWarningMsg,
                             "No connection to the service: The service does not answer");
        QTest::failOnWarning();
        client.open();
        // Each time something is heard, and it still hangs.
        for (int round = 1; round <= 3; ++round) {
            QTRY_VERIFY(client.isConnected() && waitFor(client.getCurrentVersion()));
            QCOMPARE(client.isSilent(), round > 1);
            QTRY_COMPARE(closed.size(), round);
            QVERIFY(client.isSilent());
        }
    }

    // An older one doesn't know the question.
    void takesARefusalForAnAnswer() {
        m_service->start();
        m_service->control(u"fail"_s, {{u"call"_s, u"GetHomeTunnelStatus"_s},
                                       {u"code"_s, u"UNIMPLEMENTED"_s},
                                       {u"times"_s, 1000}});
        auto options = optionsFor(*m_service);
        options.hangsAfter = 2s;
        options.askEvery = 50ms;
        DaemonClient client(options);
        QSignalSpy closed(&client, &DaemonClient::closed);
        client.open();
        QVERIFY(waitFor(client.getCurrentVersion()));
        // The next question comes only after an answer.
        qsizetype asked = 0;
        QTRY_VERIFY((asked += m_service->takeCalls().count(u"GetHomeTunnelStatus"_s)) >= 3);
        QCOMPARE(closed.size(), 0);
    }

    // Less than the limit is only slow.
    void waitsForAServiceThatIsBusy() {
        connectToService();
        m_service->control(u"freeze"_s);
        const auto version = m_client->getCurrentVersion();
        const quint64 era = m_client->era();
        QTest::qWait(200);
        QVERIFY(!version.isFinished());
        m_service->control(u"thaw"_s);
        QVERIFY(waitFor(version));
        QCOMPARE(m_client->era(), era);
    }

    void closesAndOpensOnPurpose() {
        connectToService();
        QSignalSpy closed(m_client.get(), &DaemonClient::closed);
        m_client->close();
        QCOMPARE(closed.size(), 1);
        QCOMPARE(closed[0][0].toBool(), true);
        QVERIFY(!m_client->isConnected());
        QTest::qWait(200); // several times the pause between attempts
        QVERIFY(!m_client->isConnected());
        m_client->open();
        QTRY_VERIFY(answers());
        QCOMPARE(closed.size(), 1);
    }

    void sendsNoMoreCallsAtOnceThanTheServiceTakes() {
        connectToService();
        m_service->takeCalls();
        constexpr int all = 150, atOnce = 64;
        m_service->holdNext(u"GetDevice"_s, all);
        QList<DaemonClient::Answer<account::DeviceState>> calls;
        for (int i = 0; i < all; ++i)
            calls << m_client->getDevice();
        int arrived = 0;
        const auto count = [&] { return arrived += int(m_service->takeCalls().size()); };
        QTRY_COMPARE(count(), atOnce);
        QTest::qWait(100);
        QCOMPARE(count(), atOnce);
        // Each release lets those go that are held by then.
        const auto isDone = [&] {
            m_service->release(u"GetDevice"_s);
            return std::ranges::all_of(calls, [](const auto &call) { return call.isFinished(); });
        };
        QTRY_VERIFY_WITH_TIMEOUT(isDone(), 20'000);
        for (const auto &call : calls)
            QVERIFY(call.result());
        QCOMPARE(count(), all);
    }

    void skipsEventsThatItDoesNotKnow() {
        connectToService();
        QSignalSpy received(m_client.get(), &DaemonClient::received);
        QTest::ignoreMessage(QtWarningMsg, "Skipped an event of kind 8");
        m_service->control(u"event"_s,
                           {{u"value"_s, QJsonObject{{u"leak_info"_s, QJsonObject()}}}});
        // An error that only Android has.
        QTest::ignoreMessage(QtWarningMsg, "Skipped an event of kind 1");
        m_service->control(
            u"event"_s,
            {{u"value"_s,
              QJsonObject{
                  {u"tunnel_state"_s,
                   QJsonObject{{u"error"_s,
                                QJsonObject{{u"error_state"_s,
                                             QJsonObject{{u"cause"_s, u"NOT_PREPARED"_s}}}}}}}}}});
        m_service->showScene(u"connected"_s);
        const auto hasTunnelState = [&received] {
            return std::ranges::any_of(received, [](const QVariantList &arguments) {
                const auto event = arguments[0].value<DaemonEvent>();
                const auto *state = std::get_if<tunnel::State>(&event);
                return state && state->phase == tunnel::Phase::Connected;
            });
        };
        QTRY_VERIFY(hasTunnelState());
    }

    void reportsTheProgressOfAnUpgrade() {
        connectToService();
        QSignalSpy progressed(m_client.get(), &DaemonClient::upgradeProgressed);
        QVERIFY(waitFor(m_client->startUpgrade()));
        QTRY_COMPARE(progressed.size(), 1);
        QCOMPARE(progressed[0][0].value<versions::UpgradeEvent>().step,
                 versions::UpgradeStep::DownloadStarted);
    }

    // Not every service has upgrades.
    void doesNotNeedTheEventsOfUpgrades() {
        m_service->start();
        m_service->failNext(u"AppUpgradeEventsListen"_s, u"UNIMPLEMENTED"_s);
        m_client->open();
        QTRY_VERIFY(answers());
        waitForCall(*m_service, u"AppUpgradeEventsListen"_s);
        QVERIFY(waitFor(m_client->getSettings()));
        QCOMPARE(m_client->era(), 1u);
    }

private:
    bool answers() {
        return m_client->isConnected() && waitFor(m_client->getCurrentVersion()).isOk();
    }
    void connectToService() {
        m_service->start();
        m_client->open();
        QTRY_VERIFY(answers());
        // The events are there once one has arrived.
        QSignalSpy received(m_client.get(), &DaemonClient::received);
        const auto hasEvents = [&] {
            m_service->control(u"event"_s,
                               {{u"value"_s, QJsonObject{{u"version_info"_s, QJsonObject()}}}});
            return QTest::qWaitFor([&] { return !received.isEmpty(); }, 100);
        };
        QTRY_VERIFY(hasEvents());
    }

    std::unique_ptr<FakeService> m_service;
    std::unique_ptr<DaemonClient> m_client;
};

QTEST_GUILESS_MAIN(DaemonClientTest)
#include "tst_daemon-client.moc"
