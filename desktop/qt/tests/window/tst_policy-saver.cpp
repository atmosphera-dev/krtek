// SPDX-License-Identifier: GPL-3.0-or-later
// A change of the private networks while the service is slow or silent.
#include "client-for-tests.h"
#include "policy-saver.h"
#include "private-networks/prepared-change.h"

using namespace Qt::StringLiterals;
using namespace krtek;
using app::PolicySaver;
using Contact = service::ServiceState::Contact;
using Step = networks::PolicyChange::Step;

class PolicySaverTest : public QObject {
    Q_OBJECT

private slots:
    void init() { connectToService(patience); }
    void cleanup() { m_parts.reset(); }

    void saves() {
        switchOn();
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Success);
        QTRY_VERIFY(isOn());
    }

    // The service took the change, and is never heard of again.
    void givesUpOnAChangeWithoutAnAnswer() {
        fake().holdNext(u"SetLocalNetworkAccess"_s);
        switchOn();
        QVERIFY(saver().isSaving());
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Error);
        // The next one works, and the answer to the first one is about nothing any more.
        switchOn();
        fake().release(u"SetLocalNetworkAccess"_s);
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Success);
        QTRY_VERIFY(isOn());
    }

    // Nobody knows whether it was saved, so the settings are read over the new connection.
    void savesAgainWhenTheServiceIsBack() {
        // However long the start of the next service takes.
        connectToService(std::chrono::minutes(1));
        fake().holdNext(u"SetLocalNetworkAccess"_s);
        switchOn();
        waitForCall(fake(), u"SetLocalNetworkAccess"_s);
        fake().kill();
        QTRY_VERIFY(m_parts->state.contact() != Contact::Connected);
        fake().start(u"tunnel-saved"_s);
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Success);
        QTRY_VERIFY(isOn());
    }

    // The settings that the first change asked for arrive while the second one waits for its own.
    void ignoresTheSettingsThatAnEarlierChangeAskedFor() {
        fake().showScene(u"tunnel-connected"_s);
        QTRY_VERIFY(isOn());
        fake().control(u"capture"_s, {{u"call"_s, u"GetSettings"_s},
                                      {u"seconds"_s, 1.5 * patience.count() / 1000}});
        fake().showScene(u"tunnel-saved"_s);
        QTRY_VERIFY(!isOn());
        fake().control(
            u"fail"_s,
            {{u"call"_s, u"SetLocalNetworkAccess"_s}, {u"code"_s, u"ABORTED"_s}, {u"times"_s, 2}});
        switchOn();
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Error);
        fake().delayNext(u"GetSettings"_s, 0.75 * patience.count() / 1000);
        switchOn();
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Success);
        QTRY_VERIFY(isOn());
    }

    // The service goes away while one change is saved and another one waits.
    void keepsThePageBetweenTwoChanges() {
        auto &navigation = m_parts->navigation;
        navigation.setConnectedToDaemon(true);
        navigation.push(Route::LocalNetworkSharing);
        fake().holdNext(u"SetLocalNetworkAccess"_s);
        switchOn();
        std::optional<Route> routeAtTheEnd;
        saver().save(
            policy(), [](const networks::Policy &) { return networks::PreparedChange(); },
            [&](const networks::PolicyChange &) { routeAtTheEnd = navigation.current().route; });
        fake().kill();
        QTRY_VERIFY(m_parts->state.contact() != Contact::Connected);
        navigation.setConnectedToDaemon(false);
        QTRY_VERIFY(!saver().isSaving());
        QCOMPARE(m_result, Step::Error);
        QCOMPARE(routeAtTheEnd, Route::LocalNetworkSharing);
        QCOMPARE(navigation.current().route, Route::Launch);
    }

private:
    static constexpr std::chrono::milliseconds patience{1000};

    struct Parts {
        explicit Parts(std::chrono::milliseconds saverPatience)
            : saver(client, state, navigation, saverPatience) {}

        FakeService service;
        service::DaemonClient client{optionsFor(service)};
        service::ServiceState state{client};
        Navigation navigation;
        PolicySaver saver;
    };

    // `saverPatience` is how long a change may take in all.
    void connectToService(std::chrono::milliseconds saverPatience) {
        m_parts = std::make_unique<Parts>(saverPatience);
        m_parts->service.start(u"tunnel-saved"_s);
        m_parts->client.open();
        QTRY_COMPARE(m_parts->state.contact(), Contact::Connected);
        QVERIFY(!isOn());
    }

    FakeService &fake() { return m_parts->service; }
    PolicySaver &saver() { return m_parts->saver; }
    const networks::Policy &policy() const { return *m_parts->state.settings().privateNetworks; }
    bool isOn() const { return networks::tunnelOf(policy())->enabled; }

    void switchOn() {
        const auto prepare = [shown =
                                  *networks::tunnelOf(policy())](const networks::Policy &policy) {
            return networks::prepareTunnelSwitch(policy, shown, {.enabled = true});
        };
        saver().save(policy(), prepare,
                     [this](const networks::PolicyChange &change) { m_result = change.next(); });
    }

    std::unique_ptr<Parts> m_parts;
    Step m_result = Step::Save;
};

QTEST_GUILESS_MAIN(PolicySaverTest)
#include "tst_policy-saver.moc"
