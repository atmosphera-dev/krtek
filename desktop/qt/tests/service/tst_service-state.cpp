// SPDX-License-Identifier: GPL-3.0-or-later
// What the app knows about the service: read in order after each connect, kept up to date by events,
// and old after a loss. More about the private networks is in tst_service-networks.cpp.
#include "client-for-tests.h"
#include "service-state.h"

#include <QJsonArray>
#include <QRegularExpression>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;
using Contact = ServiceState::Contact;
using networks::Supported;

namespace {

// Read one after the other, and each of them is needed. Only the first connect asks the first one.
const QStringList neededSteps{
    u"IsPerformingPostUpgrade"_s,
    u"GetAccountHistory"_s,
    u"GetTunnelState"_s,
    u"GetDevice"_s,
    u"GetSettings"_s,
    u"GetCurrentApiAccessMethod"_s,
    u"GetRelayLocations"_s,
    u"GetMigrationEvent"_s,
    u"GetCurrentVersion"_s,
    u"ShadowsocksCiphers"_s,
};

const networks::Support everything{Supported::Yes, Supported::Yes, Supported::Yes, Supported::Yes};

} // namespace

class ServiceStateTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_service = std::make_unique<FakeService>();
        makeState();
    }
    void cleanup() {
        m_state.reset();
        m_client.reset();
        m_service.reset();
    }

    void readsEverythingInOrder() {
        QCOMPARE(m_state->contact(), Contact::Never);
        connectTo(u"connected-with-features"_s);
        QStringList calls = m_service->takeCalls();
        // The events come first, so that no change is missed.
        QCOMPARE_LT(calls.indexOf(u"EventsListen"), calls.indexOf(neededSteps[0]));
        qsizetype last = -1;
        for (const QString &step : neededSteps) {
            const qsizetype position = calls.indexOf(step, last + 1);
            QVERIFY2(position > last, qPrintable(step));
            last = position;
        }
        QCOMPARE_LT(calls.indexOf(u"SplitTunnelIsSupported"), calls.indexOf(u"GetTunnelState"));
        QTRY_VERIFY((calls += m_service->takeCalls()).contains(u"GetVersionInfo"));
        QVERIFY(calls.contains(u"UpdateDevice"));

        QCOMPARE(m_state->tunnelState().phase, tunnel::Phase::Connected);
        QVERIFY(m_state->tunnelState().features.contains(tunnel::Feature::Daita));
        QCOMPARE(m_state->device().login, account::Login::LoggedIn);
        QCOMPARE(m_state->accountHistory(), m_state->device().accountNumber);
        QCOMPARE(m_state->settings().lockdownMode, true);
        QCOMPARE(m_state->relayList().countries.size(), 4);
        QCOMPARE(m_state->currentAccessMethod().name, u"Direct"_s);
        QCOMPARE(m_state->shadowsocksCiphers().size(), 2);
        QCOMPARE(m_state->migrations(), QList<settings::Migration>());
        QVERIFY(m_state->serviceVersion().startsWith(u"20"));
        QCOMPARE(m_state->isSplitTunnelSupported(), true);
        QCOMPARE(m_state->isPerformingPostUpgrade(), false);
        QTRY_COMPARE(m_state->networks().support, everything);
        QTRY_VERIFY(m_state->networks().tunnel);
        QTRY_VERIFY(m_state->networks().local);
    }

    // Nobody may see half a state.
    void saysConnectedOnlyWhenEverythingIsRead() {
        m_service->start();
        m_service->holdNext(neededSteps.last());
        QSignalSpy connected(m_state.get(), &ServiceState::connected);
        m_client->open();
        waitForCall(*m_service, neededSteps.last());
        QCOMPARE(m_state->contact(), Contact::Connecting);
        QCOMPARE(connected.size(), 0);
        m_service->release(neededSteps.last());
        QTRY_COMPARE(connected.size(), 1);
        QCOMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(connected[0][0].toBool(), true);
    }

    // The old app stopped there, until the service was started again.
    void triesAgainWhenAStepFails_data() {
        QTest::addColumn<QString>("step");
        for (const QString &step : neededSteps)
            QTest::newRow(qPrintable(step)) << step;
        QTest::newRow("EventsListen") << u"EventsListen"_s;
    }

    void triesAgainWhenAStepFails() {
        QFETCH(QString, step);
        QSignalSpy closed(m_client.get(), &DaemonClient::closed);
        QSignalSpy lost(m_state.get(), &ServiceState::contactLost);
        m_service->start();
        m_service->failNext(step, u"UNAVAILABLE"_s, u"busy"_s);
        QTest::ignoreMessage(QtWarningMsg,
                             QRegularExpression(u"^No connection to the service: .*busy$"_s));
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(closed.size(), 1);
        QCOMPARE(m_client->era(), 2u);
        QCOMPARE(lost.size(), 0); // nobody has seen it connected
    }

    // An answer from before a change can arrive after the event that tells about the change.
    void keepsWhatAnEventHasToldSinceTheQuestion() {
        m_service->start(u"logged-in"_s);
        for (const auto &call : {u"GetTunnelState"_s, u"GetDevice"_s, u"GetLocalNetworkStatus"_s})
            m_service->control(u"capture"_s, {{u"call"_s, call}});
        m_client->open();
        waitForCall(*m_service, u"GetTunnelState"_s);
        m_service->showScene(u"logged-out-tunnel-connected"_s);
        QTRY_COMPARE(m_state->networks().tunnel->phase, networks::TunnelPhase::Connected);
        QTRY_VERIFY(m_state->networks().local);
        const auto local = m_state->networks().local;
        const QJsonObject offline{{u"error_state"_s, QJsonObject{{u"cause"_s, u"IS_OFFLINE"_s}}}};
        m_service->control(
            u"event"_s,
            {{u"value"_s, QJsonObject{{u"tunnel_state"_s, QJsonObject{{u"error"_s, offline}}}}}});
        QTRY_COMPARE(m_state->tunnelState().phase, tunnel::Phase::Error);
        m_service->release(u"GetLocalNetworkStatus"_s);
        m_service->release(u"GetTunnelState"_s);
        waitForCall(*m_service, u"GetDevice"_s);
        QCOMPARE(m_state->tunnelState().phase, tunnel::Phase::Error);
        m_service->control(
            u"event"_s,
            {{u"value"_s,
              QJsonObject{{u"device"_s, QJsonObject{{u"new_state"_s,
                                                     QJsonObject{{u"state"_s, u"REVOKED"_s}}}}}}}});
        QTRY_COMPARE(m_state->device().login, account::Login::Revoked);
        m_service->release(u"GetDevice"_s);
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(m_state->device().login, account::Login::Revoked);
        QCOMPARE(m_state->networks().local, local);
    }

    void goesOnWithoutSplitTunneling() {
        m_service->start();
        m_service->failNext(u"SplitTunnelIsSupported"_s, u"UNKNOWN"_s);
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(m_state->isSplitTunnelSupported(), false);
        QCOMPARE(m_client->era(), 1u);
    }

    void followsTheEvents() {
        connectTo(u"logged-in"_s);
        QSignalSpy changed(m_state.get(), &ServiceState::settingsChanged);
        QVERIFY(waitFor(m_client->setShowBetaReleases(true)));
        QTRY_COMPARE(m_state->settings().showBetaReleases, true);
        QCOMPARE(changed.last()[0].value<settings::Settings>().showBetaReleases, false);

        waitFor(m_client->connectTunnel());
        QTRY_COMPARE(m_state->tunnelState().phase, tunnel::Phase::Connected);
        const QString method = m_state->settings().accessMethods.bridges.id;
        waitFor(m_client->useAccessMethod(method));
        QTRY_COMPARE(m_state->currentAccessMethod().id, method);

        QSignalSpy devices(m_state.get(), &ServiceState::devicesChanged);
        waitFor(m_client->removeDevice(m_state->device().accountNumber,
                                       u"aaaaaaaa-0000-4000-8000-000000000002"_s));
        QTRY_COMPARE(devices.size(), 1);
        const auto left = devices[0][0].value<account::DeviceList>();
        QCOMPARE(left.accountNumber, m_state->device().accountNumber);
        QCOMPARE(left.devices.size(), 1);

        const QJsonObject list{{u"countries"_s, QJsonArray{QJsonObject{{u"code"_s, u"xx"_s}}}}};
        m_service->control(u"event"_s, {{u"value"_s, QJsonObject{{u"relay_list"_s, list}}}});
        QTRY_COMPARE(m_state->relayList().countries.size(), 1);
        m_service->showScene(u"upgrade-available"_s);
        QTRY_VERIFY(m_state->versionInfo().suggested);
        QCOMPARE(m_state->versionInfo().suggested->changelog,
                 (QStringList{u"Faster"_s, u"Better on Linux"_s}));
    }

    void readsTheAccountHistoryAgainWithTheDevice() {
        connectTo(u"logged-in"_s);
        QSignalSpy device(m_state.get(), &ServiceState::deviceChanged);
        const QString number = m_state->device().accountNumber;
        QCOMPARE(m_state->accountHistory(), number);
        QVERIFY(waitFor(m_client->deleteAccount(number)));
        QTRY_COMPARE(m_state->device().login, account::Login::LoggedOut);
        QCOMPARE(device.last()[0].value<account::DeviceEvent>().cause,
                 account::DeviceEventCause::LoggedOut);
        QTRY_COMPARE(m_state->accountHistory(), QString());
    }

    void asksForTheEndOfTheUpgradeWithEachDevice() {
        connectTo(u"after-upgrade"_s);
        QCOMPARE(m_state->isPerformingPostUpgrade(), true);
        m_service->control(u"set"_s,
                           {{u"name"_s, u"is_performing_post_upgrade"_s}, {u"value"_s, false}});
        waitFor(m_client->login(m_state->accountHistory()));
        QTRY_COMPARE(m_state->isPerformingPostUpgrade(), false);
        m_service->takeCalls();
        waitFor(m_client->logout(account::LogoutSource::LogoutButton));
        QTRY_COMPARE(m_state->device().login, account::Login::LoggedOut);
        QVERIFY(!m_service->takeCalls().contains(u"IsPerformingPostUpgrade"));
    }

    void canDoWithoutVersions() {
        makeState(false);
        connectTo(u"upgrade-available"_s);
        m_service->showScene(u"unsupported-version"_s);
        waitFor(m_client->getCurrentVersion());
        QTRY_VERIFY(waitFor(m_client->getSettings()));
        QCOMPARE(m_state->versionInfo(), versions::VersionInfo());
        QVERIFY(!m_service->takeCalls().contains(u"GetVersionInfo"));
    }

    void tellsALossAndComesBack() {
        connectTo(u"connected"_s);
        QSignalSpy lost(m_state.get(), &ServiceState::contactLost);
        QSignalSpy connected(m_state.get(), &ServiceState::connected);
        QTRY_COMPARE(m_state->networks().support, everything);
        m_service->kill();
        QTRY_COMPARE(m_state->contact(), Contact::Lost);
        QCOMPARE(m_state->lossWasPlanned(), false);
        // Its last words stay, except for those with a revision.
        QCOMPARE(m_state->tunnelState().phase, tunnel::Phase::Connected);
        QCOMPARE(m_state->networks(), ServiceState::Networks());

        m_service->start(u"blocked"_s);
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(m_state->tunnelState().phase, tunnel::Phase::Error);
        QTRY_COMPARE(m_state->networks().support, everything);
        QCOMPARE(lost, QList<QVariantList>{{false}}); // once, for all attempts together
        QCOMPARE(connected, QList<QVariantList>{{false}});
        QVERIFY(!m_service->takeCalls().contains(u"IsPerformingPostUpgrade"));
    }

    void survivesTwentyRestarts() {
        m_client->open();
        for (int round = 0; round < 20; ++round) {
            const bool isConnected = round % 2;
            m_service->start(isConnected ? u"connected"_s : u"logged-in"_s);
            QTRY_COMPARE(m_state->contact(), Contact::Connected);
            QCOMPARE(m_state->tunnelState().phase,
                     isConnected ? tunnel::Phase::Connected : tunnel::Phase::Disconnected);
            QTRY_COMPARE(m_state->networks().support, everything);
            m_service->kill();
            QTRY_COMPARE(m_state->contact(), Contact::Lost);
        }
    }

    void sleepsAndWakesUp() {
        connectTo(u"connected"_s);
        QSignalSpy lost(m_state.get(), &ServiceState::contactLost);
        m_client->close();
        QCOMPARE(m_state->contact(), Contact::Lost);
        QCOMPARE(m_state->lossWasPlanned(), true);
        QCOMPARE(lost, QList<QVariantList>{{true}});
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(m_state->lossWasPlanned(), false);
        QCOMPARE(lost.size(), 1);
    }

    // The service has died while the computer slept. That is a real loss, and told once.
    void tellsWhenTheServiceIsGoneAfterTheSleep() {
        connectTo(u"connected"_s);
        QSignalSpy lost(m_state.get(), &ServiceState::contactLost);
        QSignalSpy closed(m_client.get(), &DaemonClient::closed);
        m_client->close();
        m_service->kill();
        m_client->open();
        QTRY_VERIFY(closed.size() >= 4);
        QCOMPARE(m_state->contact(), Contact::Lost);
        QCOMPARE(m_state->lossWasPlanned(), false);
        QCOMPARE(lost, (QList<QVariantList>{{true}, {false}}));
    }

    // It answers again, but not to everything.
    void tellsWhenTheServiceFailsAfterTheSleep() {
        connectTo(u"connected"_s);
        QSignalSpy lost(m_state.get(), &ServiceState::contactLost);
        m_client->close();
        m_service->failNext(u"GetSettings"_s, u"UNAVAILABLE"_s, u"busy"_s);
        QTest::ignoreMessage(QtWarningMsg,
                             QRegularExpression(u"^No connection to the service: .*busy$"_s));
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(lost, (QList<QVariantList>{{true}, {false}}));
    }

    void tellsWhenTheCiphersChange() {
        QSignalSpy changed(m_state.get(), &ServiceState::shadowsocksCiphersChanged);
        connectTo(u"logged-in"_s);
        QCOMPARE(changed.size(), 1);
        m_client->close();
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(changed.size(), 1); // the same as before
    }

    void sleepsBeforeItHasEverConnected() {
        QSignalSpy lost(m_state.get(), &ServiceState::contactLost);
        m_client->open();
        m_client->close();
        QCOMPARE(m_state->contact(), Contact::Never);
        QCOMPARE(m_state->lossWasPlanned(), false);
        QCOMPARE(lost.size(), 0);
    }

private:
    void makeState(bool wantsVersionInfo = true) {
        m_state.reset();
        m_client = std::make_unique<DaemonClient>(optionsFor(*m_service));
        m_state = std::make_unique<ServiceState>(*m_client, wantsVersionInfo);
    }
    void connectTo(const QString &scene) {
        m_service->start(scene);
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
    }

    std::unique_ptr<FakeService> m_service;
    std::unique_ptr<DaemonClient> m_client;
    std::unique_ptr<ServiceState> m_state;
};

QTEST_GUILESS_MAIN(ServiceStateTest)
#include "tst_service-state.moc"
