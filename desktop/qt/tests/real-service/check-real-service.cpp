// SPDX-License-Identifier: GPL-3.0-or-later
// The client against the real service, in a virtual machine: check-real-service <restart command...>
//
// Not a part of the normal tests, because it needs the installed service and changes its settings. It
// puts them back. It never logs in, never switches a tunnel on, and needs no network. See
// check-real-service.sh.
#include "service-state.h"

#include <QCoreApplication>
#include <QProcess>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;
using Contact = ServiceState::Contact;
using networks::Supported;

namespace {

constexpr int patience = 60'000;

QStringList restartCommand;

template <typename Outcome> Outcome waitFor(const QFuture<Outcome> &future) {
    if (!QTest::qWaitFor([&future] { return future.isFinished(); }, patience))
        qFatal("The call gets no answer");
    return future.result();
}

// Keys that belong to nobody.
const QByteArray configuration = "[Interface]\n"
                                 "PrivateKey = GBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGFg=\n"
                                 "Address = 10.99.0.2/32\n"
                                 "DNS = 10.99.0.1\n"
                                 "MTU = 1380\n"
                                 "[Peer]\n"
                                 "PublicKey = KCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKGg=\n"
                                 "AllowedIPs = 10.99.0.0/24\n"
                                 "Endpoint = 192.0.2.1:51820\n";

} // namespace

class RealServiceCheck : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() {
        m_client.open();
        QTRY_COMPARE_WITH_TIMEOUT(m_state.contact(), Contact::Connected, patience);
        QCOMPARE(policy().tunnels.size(), 0); // or this isn't a machine for tests
    }

    void readsItsState() {
        qInfo().noquote() << "Service" << m_state.serviceVersion() << "with"
                          << m_state.relayList().countries.size() << "countries";
        QVERIFY(!m_state.serviceVersion().isEmpty());
        QCOMPARE_GT(m_state.relayList().countries.size(), 10);
        QCOMPARE_GT(m_state.shadowsocksCiphers().size(), 0);
        QVERIFY(m_state.tunnelState().phase != tunnel::Phase::Unknown);
        QVERIFY(m_state.device().login != account::Login::Unknown);
        QVERIFY(!m_state.currentAccessMethod().name.isEmpty());
        QVERIFY(std::holds_alternative<settings::RelayChoice>(m_state.settings().relay));
        QVERIFY(m_state.isSplitTunnelSupported());
        const networks::Support all{Supported::Yes, Supported::Yes, Supported::Yes, Supported::Yes};
        QTRY_COMPARE(m_state.networks().support, all);
        QTRY_VERIFY(m_state.networks().tunnel);
        QTRY_VERIFY(m_state.networks().local);
        QCOMPARE(m_state.networks().tunnel->phase, networks::TunnelPhase::Inactive);
    }

    void seesAChangeOfAutoConnect() {
        const bool before = m_state.settings().autoConnect;
        for (const bool on : {!before, before}) {
            QVERIFY(waitFor(m_client.setAutoConnect(on)));
            QTRY_COMPARE(m_state.settings().autoConnect, on);
        }
    }

    void writesSettingsBackAsTheyAre() {
        const auto before = m_state.settings();
        const auto &choice = std::get<settings::RelayChoice>(before.relay);
        QVERIFY(waitFor(m_client.setRelayChoice(choice)));
        QVERIFY(waitFor(m_client.setObfuscation(before.obfuscation)));
        QVERIFY(waitFor(m_client.setDnsOptions(before.tunnelOptions.dns)));
        const auto after = waitFor(m_client.getSettings());
        QVERIFY(after);
        QCOMPARE(after.value().relay, before.relay);
        QCOMPARE(after.value().obfuscation, before.obfuscation);
        QCOMPARE(after.value().tunnelOptions, before.tunnelOptions);
    }

    void namesAnErrorOfTheService() {
        const relays::CustomList list{.name = u"krtek-check"_s,
                                      .locations = {{.country = u"se"_s}}};
        QVERIFY(waitFor(m_client.createCustomList(list)));
        QCOMPARE(waitFor(m_client.createCustomList(list)).error(),
                 settings::NameError::AlreadyExists);
        const auto settings = waitFor(m_client.getSettings());
        QVERIFY(settings);
        const auto &lists = settings.value().customLists;
        const auto created = std::ranges::find(lists, list.name, &relays::CustomList::name);
        QVERIFY(created != lists.end());
        QVERIFY(waitFor(m_client.deleteCustomList(created->id)));
        const auto missing = waitFor(m_client.deleteCustomList(created->id));
        QCOMPARE(missing.error().code, StatusCode::NotFound);
        QCOMPARE(missing.error().message, u"Custom list not found"_s);
    }

    void asksWhichServersFit() {
        const auto answer = waitFor(m_client.partitionRelays(
            {.kind = relays::QueryKind::SingleHop,
             .entry = {.general = {.location = relays::LocationId{.country = u"se"_s}}}}));
        QVERIFY(answer);
        QCOMPARE_GT(answer.value().matches.size(), 0);
        QCOMPARE_GT(answer.value().discards.size(), 0);
    }

    void importsChangesAndDeletesATunnel() {
        const auto preview = waitFor(m_client.previewImport(configuration));
        QVERIFY(preview);
        QCOMPARE(preview.value().endpointHost, u"192.0.2.1"_s);
        const networks::ImportConfirmation confirmation{.draftId = preview.value().draftId};
        QVERIFY(waitFor(m_client.confirmImport(confirmation)));
        QCOMPARE(waitFor(m_client.confirmImport(confirmation)).error().problem,
                 networks::ImportProblem::PreviewExpired);
        QTRY_COMPARE(policy().tunnels.size(), 1);
        QCOMPARE(policy().tunnels[0].enabled, false);

        // Compare and set, with settings that the service itself has written.
        const auto old = policy();
        auto changed = old;
        changed.tunnels[0].routedRanges = {u"10.99.0.0/25"_s};
        changed.rules << networks::LocalRule{.id = u"00000000-0000-4000-8000-000000000001"_s,
                                             .name = u"check"_s,
                                             .ranges = {u"192.168.77.0/24"_s}};
        QVERIFY(waitFor(m_client.setPolicy(changed)));
        QTRY_COMPARE(policy().tunnels[0].routedRanges, changed.tunnels[0].routedRanges);
        QCOMPARE(policy().rules, changed.rules);
        QCOMPARE(waitFor(m_client.setPolicy(old)).error(), networks::PolicyError::Conflict);

        auto withoutRule = policy();
        withoutRule.rules.clear();
        QVERIFY(waitFor(m_client.setPolicy(withoutRule)));
        QTRY_COMPARE(policy().rules.size(), 0);
        QVERIFY(waitFor(m_client.deleteTunnel(policy().snapshot)));
        QTRY_COMPARE(policy().tunnels.size(), 0);
    }

    void survivesRestartsOfTheService() {
        for (int round = 0; round < 3; ++round) {
            QSignalSpy lost(&m_state, &ServiceState::contactLost);
            QSignalSpy connected(&m_state, &ServiceState::connected);
            QProcess restart;
            restart.start(restartCommand.first(), restartCommand.sliced(1));
            QTRY_COMPARE_WITH_TIMEOUT(connected.size(), 1, patience);
            QCOMPARE(lost.size(), 1);
            QTRY_COMPARE_WITH_TIMEOUT(restart.state(), QProcess::NotRunning, patience);
            QCOMPARE(restart.exitCode(), 0);
            QCOMPARE(policy().tunnels.size(), 0);
            QTRY_VERIFY(m_state.networks().tunnel);
        }
    }

private:
    // Nothing readable would end this program, which is a failure too.
    const networks::Policy &policy() const { return m_state.settings().privateNetworks.value(); }

    DaemonClient m_client; // as in the app: the real path, and root has to own it
    ServiceState m_state{m_client};
};

int main(int argc, char **argv) {
    const QCoreApplication application(argc, argv);
    restartCommand = QCoreApplication::arguments().sliced(1);
    if (restartCommand.isEmpty())
        qFatal("Usage: check-real-service <restart command...>");
    RealServiceCheck check;
    return QTest::qExec(&check);
}

#include "check-real-service.moc"
