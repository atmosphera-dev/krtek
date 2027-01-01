// SPDX-License-Identifier: GPL-3.0-or-later
// The status of the private networks during one connection, and what the service supports. From the
// first part of test/unit/private-networks/private-networks.spec.ts.
#include "client-for-tests.h"
#include "service-state.h"

#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;
using namespace krtek;
using namespace krtek::service;
using Contact = ServiceState::Contact;
using networks::Supported;

class ServiceNetworksTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_service = std::make_unique<FakeService>();
        m_client = std::make_unique<DaemonClient>(optionsFor(*m_service));
        m_state = std::make_unique<ServiceState>(*m_client);
    }
    void cleanup() {
        m_state.reset();
        m_client.reset();
        m_service.reset();
    }

    // Only a newer revision of the tunnel counts.
    void ignoresAnOldStatusOfTheTunnel() {
        connectTo(u"logged-in"_s);
        QTRY_VERIFY(m_state->networks().tunnel);
        const auto send = [this](int revision, int handshake) {
            sendEvent(u"home_tunnel_status"_s,
                      {{u"revision"_s, revision}, {u"last_handshake_unix_seconds"_s, handshake}});
        };
        send(50, 5);
        QTRY_COMPARE(m_state->networks().tunnel->revision, 50u);
        QSignalSpy changed(m_state.get(), &ServiceState::networksChanged);
        send(49, 99);
        send(50, 99);
        send(51, 7);
        QTRY_COMPARE(m_state->networks().tunnel->revision, 51u);
        QCOMPARE(m_state->networks().tunnel->lastHandshake, 7);
        QCOMPARE(changed.size(), 1);
    }

    // The service repeats a revision when only details have changed.
    void takesTheSameRevisionOfTheLocalStatus() {
        connectTo(u"logged-in"_s);
        QTRY_VERIFY(m_state->networks().local);
        const auto send = [this](int revision, const QString &forwarding) {
            sendEvent(u"local_network_status"_s,
                      {{u"revision"_s, revision},
                       {u"forwarding"_s, forwarding},
                       {u"current_wifi"_s, QJsonObject{{u"unknown"_s, u"NOT_ON_WIFI"_s}}}});
        };
        send(70, u"OFF"_s);
        QTRY_COMPARE(m_state->networks().local->revision, 70u);
        send(69, u"FAILED"_s);
        send(70, u"ACTIVE"_s);
        QTRY_COMPARE(m_state->networks().local->forwarding, networks::Forwarding::Active);
        QCOMPARE(m_state->networks().local->revision, 70u);
    }

    void keepsAnEventThatOvertakesTheFirstStatus() {
        m_service->start();
        m_service->holdNext(u"GetHomeTunnelStatus"_s);
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        sendEvent(u"home_tunnel_status"_s, {{u"revision"_s, 20}, {u"connecting"_s, QJsonObject()}});
        QTRY_VERIFY(m_state->networks().tunnel);
        m_service->release(u"GetHomeTunnelStatus"_s);
        QVERIFY(waitFor(m_client->getSettings()));
        QCOMPARE(m_state->networks().tunnel->revision, 20u);
    }

    void startsOverWithTheRevisionsOfANewService() {
        connectTo(u"logged-in"_s);
        sendEvent(u"home_tunnel_status"_s, {{u"revision"_s, 90}, {u"connecting"_s, QJsonObject()}});
        QTRY_VERIFY(m_state->networks().tunnel && m_state->networks().tunnel->revision == 90);
        m_service->kill();
        QTRY_COMPARE(m_state->contact(), Contact::Lost);
        m_service->start(u"tunnel-connected"_s);
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QTRY_VERIFY(m_state->networks().tunnel);
        QCOMPARE_LT(m_state->networks().tunnel->revision, 90u);
        QCOMPARE(m_state->networks().tunnel->phase, networks::TunnelPhase::Connected);
    }

    void goesOnWithAnOldService() {
        connectTo(u"old-service"_s);
        const networks::Support nothing{Supported::No, Supported::No, Supported::No, Supported::No};
        QTRY_COMPARE(m_state->networks().support, nothing);
        QVERIFY(!m_state->networks().tunnel);
        QVERIFY(!m_state->networks().local);
        QCOMPARE(m_client->era(), 1u);
    }

    // It may only have been busy for a moment.
    void asksForTheFirstStatusUntilThereIsOne() {
        m_service->start(u"tunnel-connected"_s);
        m_service->failNext(u"GetHomeTunnelStatus"_s, u"UNAVAILABLE"_s);
        m_service->failNext(u"GetLocalNetworkStatus"_s, u"UNAVAILABLE"_s);
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QTRY_VERIFY(m_state->networks().tunnel && m_state->networks().local);
        QCOMPARE(m_state->networks().tunnel->phase, networks::TunnelPhase::Connected);
        const auto calls = m_service->takeCalls();
        QCOMPARE(calls.count(u"GetHomeTunnelStatus"_s), 2);
        QCOMPARE(calls.count(u"GetLocalNetworkStatus"_s), 2);
    }

    void doesNotAskAgainForWhatAnEventHasBrought() {
        m_service->start();
        // Always, so that it is only the event that brings it, however long the start takes.
        m_service->control(u"fail"_s, {{u"call"_s, u"GetHomeTunnelStatus"_s},
                                       {u"code"_s, u"UNAVAILABLE"_s},
                                       {u"times"_s, 1000}});
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        sendEvent(u"home_tunnel_status"_s, {{u"revision"_s, 20}, {u"connecting"_s, QJsonObject()}});
        QTRY_VERIFY(m_state->networks().tunnel);
        // One may have been on its way.
        QVERIFY(waitFor(m_client->getCurrentVersion()));
        const auto asked = m_service->takeCalls().count(u"GetHomeTunnelStatus"_s);
        QCOMPARE_GE(asked, 1);
        // The next one would come after this pause. Each one that has failed made it longer.
        auto pause = ServiceState::pauseForStatus();
        for (qsizetype failed = 1; failed < asked; ++failed)
            pause.next();
        QTest::qWait(pause.next() + 200ms);
        QVERIFY(waitFor(m_client->getCurrentVersion()));
        QCOMPARE(m_service->takeCalls().count(u"GetHomeTunnelStatus"_s), 0);
        QCOMPARE(m_state->networks().tunnel->revision, 20u);
    }

    // What a real call shows is worth more than the first question, also when that is answered later.
    void learnsFromRealCalls() {
        m_service->start();
        m_service->holdNext(u"RunDnsCheck"_s);
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
        QCOMPARE(m_state->networks().support.dnsCheck, Supported::Unknown);
        waitFor(m_client->runDnsCheck(u"nas.home"_s));
        QCOMPARE(m_state->networks().support.dnsCheck, Supported::Yes);
        m_service->failNext(u"RunDnsCheck"_s, u"UNIMPLEMENTED"_s);
        waitFor(m_client->runDnsCheck(u"nas.home"_s));
        QCOMPARE(m_state->networks().support.dnsCheck, Supported::No);
        m_service->release(u"RunDnsCheck"_s);
        QVERIFY(waitFor(m_client->getSettings()));
        QCOMPARE(m_state->networks().support.dnsCheck, Supported::No);
    }

private:
    void connectTo(const QString &scene) {
        m_service->start(scene);
        m_client->open();
        QTRY_COMPARE(m_state->contact(), Contact::Connected);
    }
    void sendEvent(const QString &kind, const QJsonObject &value) {
        m_service->control(u"event"_s, {{u"value"_s, QJsonObject{{kind, value}}}});
    }

    std::unique_ptr<FakeService> m_service;
    std::unique_ptr<DaemonClient> m_client;
    std::unique_ptr<ServiceState> m_state;
};

QTEST_GUILESS_MAIN(ServiceNetworksTest)
#include "tst_service-networks.moc"
