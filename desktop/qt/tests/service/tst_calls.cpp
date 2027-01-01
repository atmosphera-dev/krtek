// SPDX-License-Identifier: GPL-3.0-or-later
// Every call of the client: what the service gets, what comes back, and how it fails.
#include "client-for-tests.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;
using networks::ImportProblem;

namespace {

const QString ownNumber = u"1234123412341234"_s;
const QString tunnelId = u"b0b28095-1f34-48e9-b432-7844a81d7ca5"_s;

const QByteArray configuration = "[Interface]\n"
                                 "PrivateKey = GBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGFg=\n"
                                 "Address = 10.99.0.2/32\n"
                                 "DNS = 10.99.0.1, home.arpa\n"
                                 "Table = off\n"
                                 "[Peer]\n"
                                 "PublicKey = KCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKGg=\n"
                                 "AllowedIPs = 10.99.0.0/24\n"
                                 "Endpoint = 192.0.2.1:51820\n";

QJsonObject json(const char *text) {
    QJsonParseError error;
    const auto document = QJsonDocument::fromJson(text, &error);
    if (error.error != QJsonParseError::NoError)
        qFatal("Wrong JSON in the test: %s", text);
    return document.object();
}

} // namespace

class CallsTest : public QObject {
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

    // Calls without an answer of their own, and what they send.
    void sendsWhatItIsTold() {
        connectTo(u"logged-in"_s);
        const QJsonValue nothing = QJsonObject();
        const auto check = [this](const QString &call, const QJsonValue &request, auto answer) {
            const auto result = waitFor(answer);
            QVERIFY2(result, qPrintable(call));
            QCOMPARE(m_service->takeRequest(call), request);
        };
        auto &client = *m_client;
        check(u"ConnectTunnel"_s, nothing, client.connectTunnel());
        check(u"ReconnectTunnel"_s, nothing, client.reconnectTunnel());
        check(u"DisconnectTunnel"_s, u"desktop tray-disconnect"_s,
              client.disconnectTunnel(tunnel::DisconnectSource::TrayDisconnect));
        check(u"SetAllowLan"_s, true, client.setAllowLan(true));
        check(u"SetShowBetaReleases"_s, true, client.setShowBetaReleases(true));
        check(u"SetLockdownMode"_s, true, client.setLockdownMode(true));
        check(u"SetAutoConnect"_s, true, client.setAutoConnect(true));
        check(u"SetEnableIpv6"_s, false, client.setEnableIpv6(false));
        check(u"SetEnableDaita"_s, true, client.setDaita(true));
        check(u"SetEnableRecents"_s, false, client.setEnableRecents(false));
        check(u"SetQuantumResistantTunnel"_s, json(R"({"state": "OFF"})"),
              client.setQuantumResistant(false));
        check(u"SetWireguardMtu"_s, 1300, client.setMtu(1300));
        check(u"SetDnsOptions"_s,
              json(R"({"state": "CUSTOM", "default_options": {"block_ads": true},
                       "custom_options": {"addresses": ["10.0.0.1"]}})"),
              client.setDnsOptions({.state = settings::DnsState::Custom,
                                    .addresses = {u"10.0.0.1"_s},
                                    .blockAds = true}));
        check(u"SetRelaySettings"_s,
              json(R"({"normal": {"location": {"location": {"country": "de", "city": "fra"}},
                       "providers": ["M247"], "ownership": "RENTED",
                       "wireguard_constraints": {"multihop": "Never"}}})"),
              client.setRelayChoice(
                  {.location = relays::LocationId{.country = u"de"_s, .city = u"fra"_s},
                   .providers = {u"M247"_s},
                   .ownership = relays::Ownership::Rented,
                   .multihop = settings::Multihop::Never}));
        check(u"SetObfuscationSettings"_s,
              json(R"({"selected_obfuscation": "UDP2TCP", "udp2tcp": {"port": 443},
                       "shadowsocks": {}, "wireguard_port": {}, "lwo": {}})"),
              client.setObfuscation(
                  {.mode = settings::ObfuscationMode::Udp2Tcp, .udp2tcpPort = 443}));
        check(u"ApplyJsonSettings"_s, u"{}"_s, client.applyJsonSettings(u"{}"_s));
        check(u"ClearAllRelayOverrides"_s, nothing, client.clearRelayOverrides());
        check(u"ClearMigrationMessage"_s, nothing, client.clearMigrations());
        check(u"AddSplitTunnelApp"_s, u"/bin/a"_s, client.addSplitTunnelApp(u"/bin/a"_s));
        check(u"RemoveSplitTunnelApp"_s, u"/bin/a"_s, client.removeSplitTunnelApp(u"/bin/a"_s));
        check(u"SetSplitTunnelState"_s, true, client.setSplitTunnel(true));
        check(u"CheckVolumes"_s, nothing, client.checkVolumes());
        check(u"PrepareRestartV2"_s, true, client.prepareRestart(true));
        check(u"AppUpgrade"_s, nothing, client.startUpgrade());
        check(u"AppUpgradeAbort"_s, nothing, client.abortUpgrade());
        check(u"UpdateDevice"_s, nothing, client.updateDevice());
        check(u"ClearAccountHistory"_s, nothing, client.clearAccountHistory());
        check(u"RemoveDevice"_s, json(R"({"account_number": "1234123412341234",
                       "device_id": "aaaaaaaa-0000-4000-8000-000000000002"})"),
              client.removeDevice(ownNumber, u"aaaaaaaa-0000-4000-8000-000000000002"_s));
        check(u"LogoutAccount"_s, u"desktop gui-logout-button"_s,
              client.logout(account::LogoutSource::LogoutButton));
        check(u"LoginAccount"_s, ownNumber, client.login(ownNumber));
        check(u"DeleteAccount"_s, ownNumber, client.deleteAccount(ownNumber));
    }

    void readsWhatTheServiceKnows() {
        connectTo(u"connected"_s);
        auto &client = *m_client;
        QCOMPARE(valueOf(client.getTunnelState()).phase, tunnel::Phase::Connected);
        QCOMPARE(valueOf(client.getTunnelState()).relay->location->hostname, u"se-got-wg-001"_s);
        QCOMPARE(valueOf(client.getDevice()).accountNumber, ownNumber);
        QCOMPARE(valueOf(client.getAccountHistory()), ownNumber);
        QCOMPARE_GT(valueOf(client.getExpiry(ownNumber)), QDateTime::currentDateTime());
        QCOMPARE(valueOf(client.listDevices(ownNumber)).size(), 2);
        QCOMPARE(valueOf(client.getWwwAuthToken()), u"token"_s);
        const auto settings = valueOf(client.getSettings());
        QCOMPARE(std::get<settings::RelayChoice>(settings.relay).location->country, u"se"_s);
        QVERIFY(settings.privateNetworks);
        QCOMPARE(valueOf(client.getMigrations()), QList<settings::Migration>());
        QCOMPARE(valueOf(client.getRelayList()).countries.size(), 4);
        QCOMPARE(valueOf(client.getCurrentAccessMethod()).name, u"Direct"_s);
        QCOMPARE(valueOf(client.getShadowsocksCiphers()),
                 (QStringList{u"aes-256-gcm"_s, u"chacha20-ietf-poly1305"_s}));
        QCOMPARE(valueOf(client.isSplitTunnelSupported()), true);
        QCOMPARE(valueOf(client.needsFullDiskPermissions()), false);
        QCOMPARE(valueOf(client.isPerformingPostUpgrade()), false);
        QVERIFY(valueOf(client.getCurrentVersion()).startsWith(u"20"));
        QCOMPARE(valueOf(client.getVersionInfo()).supported, true);
        QCOMPARE(valueOf(client.getUpgradeCacheFolder()), u"/var/cache/krtek/mullvad-update"_s);
        QCOMPARE(valueOf(client.getTunnelStatus()).phase, networks::TunnelPhase::Inactive);
        QCOMPARE(valueOf(client.getLocalStatus()).forwarding, networks::Forwarding::Off);
    }

    void asksWhichServersFit() {
        connectTo(u"logged-in"_s);
        const auto entry = relays::EntryQuery{
            .general = {.location = relays::LocationId{.country = u"se"_s}}, .daita = true};
        const auto single = valueOf(
            m_client->partitionRelays({.kind = relays::QueryKind::SingleHop, .entry = entry}));
        QCOMPARE(single.matches.size(), 2);
        const auto automatic = valueOf(
            m_client->partitionRelays({.kind = relays::QueryKind::AutoHop, .entry = entry}));
        QCOMPARE(automatic.matches.size(), 5);
        QVERIFY(automatic.matches.contains(relays::Match{u"se-got-wg-002"_s, true}));
        const auto isSwitchedOff = [](const relays::Discard &relay) {
            return relay.hostname == u"se-sto-wg-001" && relay.inactive && !relay.location;
        };
        QVERIFY(std::ranges::any_of(single.discards, isSwitchedOff));
    }

    void createsAndUsesAnAccount() {
        connectTo(u"logged-out"_s);
        QCOMPARE(valueOf(m_client->createAccount()), u"4321432143214321"_s);
        QCOMPARE(valueOf(m_client->getDevice()).login, account::Login::LoggedIn);
        const auto voucher = valueOf(m_client->submitVoucher(u"AAAA-BBBB-CCCC-DDDD"_s));
        QCOMPARE(voucher.secondsAdded, 30 * 86400);
        QCOMPARE(m_service->takeRequest(u"SubmitVoucher"_s), u"AAAA-BBBB-CCCC-DDDD"_s);
        QCOMPARE(waitFor(m_client->submitVoucher(u"AAAA-BBBB-CCCC-DDDD"_s)).error(),
                 account::VoucherError::AlreadyUsed);
        QCOMPARE(waitFor(m_client->submitVoucher(u"NONE"_s)).error(),
                 account::VoucherError::Invalid);
    }

    void tellsWhyALoginFails() {
        connectTo(u"too-many-devices"_s);
        QCOMPARE(waitFor(m_client->login(ownNumber)).error(), account::LoginError::TooManyDevices);
        QCOMPARE(waitFor(m_client->login(u"1"_s)).error(), account::LoginError::InvalidAccount);
        m_service->failNext(u"LoginAccount"_s, u"UNAVAILABLE"_s);
        QCOMPARE(waitFor(m_client->login(ownNumber)).error(), account::LoginError::Communication);
        QCOMPARE(waitFor(m_client->getExpiry(u"1"_s)).error(),
                 account::AccountDataError::InvalidAccount);
    }

    // From test/unit/delete-account.spec.ts: exactly the number that the user confirmed.
    void deletesOnlyTheConfirmedAccount() {
        connectTo(u"logged-in"_s);
        QCOMPARE(waitFor(m_client->deleteAccount(u"4321432143214321"_s)).error(),
                 account::DeletionError::NumberDiffers);
        QCOMPARE(m_service->takeRequest(u"DeleteAccount"_s), u"4321432143214321"_s);
        m_service->failNext(u"DeleteAccount"_s, u"DEADLINE_EXCEEDED"_s);
        QCOMPARE(waitFor(m_client->deleteAccount(ownNumber)).error(),
                 account::DeletionError::MayBeDeleted);
        QVERIFY(waitFor(m_client->deleteAccount(ownNumber)));
        QCOMPARE(valueOf(m_client->getAccountHistory()), QString());
    }

    void changesCustomLists() {
        connectTo(u"custom-lists"_s);
        const relays::CustomList list{.name = u"Mine"_s, .locations = {{.country = u"de"_s}}};
        QVERIFY(waitFor(m_client->createCustomList(list)));
        QCOMPARE(waitFor(m_client->createCustomList(list)).error(),
                 settings::NameError::AlreadyExists);
        auto lists = valueOf(m_client->getSettings()).customLists;
        QCOMPARE(lists.size(), 3);
        QCOMPARE(lists[2].locations, list.locations);
        lists[2].name = u"Nordic"_s;
        QCOMPARE(waitFor(m_client->updateCustomList(lists[2])).error(),
                 settings::NameError::AlreadyExists);
        lists[2].name = u"Other"_s;
        QVERIFY(waitFor(m_client->updateCustomList(lists[2])));
        QVERIFY(waitFor(m_client->deleteCustomList(lists[0].id)));
        QCOMPARE(waitFor(m_client->deleteCustomList(lists[0].id)).error(),
                 (CallError{.code = StatusCode::NotFound, .message = u"Custom list not found"_s}));
        lists.removeFirst();
        QCOMPARE(valueOf(m_client->getSettings()).customLists, lists);
    }

    void changesAccessMethods() {
        connectTo(u"api-methods"_s);
        const settings::Proxy proxy =
            settings::Shadowsocks{u"192.0.2.9"_s, 443, u"secret"_s, u"aes-256-gcm"_s};
        settings::AccessMethod method{.name = u"Mine"_s, .enabled = true, .method = proxy};
        method.id = valueOf(m_client->addAccessMethod(method));
        QVERIFY(!method.id.isEmpty());
        QCOMPARE(waitFor(m_client->addAccessMethod(method)).error(),
                 settings::NameError::AlreadyExists);
        auto custom = valueOf(m_client->getSettings()).accessMethods.custom;
        QCOMPARE(custom.size(), 4);
        QCOMPARE(custom[3], method);
        method.name = u"Remote"_s;
        QCOMPARE(waitFor(m_client->updateAccessMethod(method)).error(),
                 settings::NameError::AlreadyExists);
        method.name = u"Changed"_s;
        QVERIFY(waitFor(m_client->updateAccessMethod(method)));
        QVERIFY(waitFor(m_client->useAccessMethod(method.id)));
        QCOMPARE(valueOf(m_client->getCurrentAccessMethod()), method);
        QCOMPARE(valueOf(m_client->testAccessMethod(method.id)), true);
        m_service->control(u"set"_s, {{u"name"_s, u"working_proxies"_s}, {u"value"_s, false}});
        QCOMPARE(valueOf(m_client->testProxy(proxy)), false);
        QCOMPARE(m_service->takeRequest(u"TestCustomApiAccessMethod"_s),
                 json(R"({"shadowsocks": {"ip": "192.0.2.9", "port": 443, "password": "secret",
                                          "cipher": {"name": "aes-256-gcm"}}})"));
        QVERIFY(waitFor(m_client->removeAccessMethod(method.id)));
        QCOMPARE(valueOf(m_client->getSettings()).accessMethods.custom, custom.first(3));
    }

    // From test/unit/private-networks/daemon-rpc.spec.ts.
    void savesAChangeOnce() {
        connectTo(u"tunnel-saved"_s);
        auto policy = readPolicy();
        policy.enabled = true;
        m_service->takeCalls();
        QVERIFY(waitFor(m_client->setPolicy(policy)));
        QCOMPARE(readPolicy().enabled, true);
        QCOMPARE(readPolicy().tunnels, policy.tunnels);

        // The app knows of the new settings, so it doesn't even ask.
        m_service->takeCalls();
        QCOMPARE(waitFor(m_client->setPolicy(policy)).error(), networks::PolicyError::Conflict);
        QCOMPARE(waitFor(m_client->deleteTunnel(policy.snapshot)).error(),
                 networks::DeleteTunnelError::Conflict);
        QCOMPARE(m_service->takeCalls(), QStringList());
        // The same change works in the settings that were just read.
        policy = readPolicy();
        policy.enabled = false;
        QVERIFY(waitFor(m_client->setPolicy(policy)));
        QCOMPARE(readPolicy().enabled, false);
    }

    void reportsAConflictThatOnlyTheServiceKnows() {
        connectTo(u"rules"_s);
        auto policy = readPolicy();
        policy.rules[0].name = u"Changed"_s;
        m_service->failNext(u"SetLocalNetworkAccess"_s, u"ABORTED"_s, u"canary"_s);
        QCOMPARE(waitFor(m_client->setPolicy(policy)).error(), networks::PolicyError::Conflict);
        policy.rules[0].ranges = {u"8.8.8.0/24"_s};
        QCOMPARE(waitFor(m_client->setPolicy(policy)).error(), networks::PolicyError::Invalid);
        policy.rules[0].ranges = {u"10.0.0.0/8"_s};
        QVERIFY(waitFor(m_client->setPolicy(policy)));
        QCOMPARE(readPolicy().rules, policy.rules);
    }

    // The whole way: stored by a newer service, read, changed, saved.
    void keepsWhatANewerServiceHasStored() {
        connectTo(u"rules"_s);
        const auto stored = [this] {
            return QByteArray::fromBase64(m_service->control(u"policy"_s).toString().toLatin1());
        };
        const QByteArray unknown = QByteArray::fromHex("b20603") + "new"; // field 102
        // In the settings, and in a rule of its own.
        const QByteArray rule = QByteArray::fromHex("0a24") + tunnelId.toLatin1() + unknown;
        const QByteArray policyBytes =
            stored() + unknown + QByteArray::fromHex("12") + char(rule.size()) + rule;
        m_service->control(u"store_policy"_s,
                           {{u"value"_s, QString::fromLatin1(policyBytes.toBase64())}});
        QCOMPARE(stored().count(unknown), 2);
        auto policy = readPolicy();
        QCOMPARE(policy.rules.size(), 3);
        policy.rules[2].name = u"Mine"_s;
        policy.skipLocalRulesForExcludedApps = false;
        QVERIFY(waitFor(m_client->setPolicy(policy)));
        QCOMPARE(readPolicy().rules[2].name, u"Mine"_s);
        QCOMPARE(stored().count(unknown), 2);
    }

    // The whole way: a service from before there were groups of conditions.
    void keepsTheConditionsOfAnOlderService() {
        using namespace networks;
        connectTo(u"tunnel-with-conditions"_s);
        m_service->control(u"set"_s, {{u"name"_s, u"knows_groups"_s}, {u"value"_s, false}});
        auto policy = readPolicy();
        const auto conditions = policy.tunnels[0].conditions;
        QVERIFY(conditions.enabled);
        QCOMPARE(conditions.groups.size(), 2);
        policy.skipLocalRulesForExcludedApps = !policy.skipLocalRulesForExcludedApps;
        QVERIFY(waitFor(m_client->setPolicy(policy)));
        QCOMPARE(readPolicy().tunnels[0].conditions, conditions);

        const auto save = [this](const Conditions &conditions) {
            auto policy = readPolicy();
            policy.tunnels[0].conditions = conditions;
            return waitFor(m_client->setPolicy(policy));
        };
        const ConditionGroup wired{.network = GroupNetwork::Ethernet};
        QCOMPARE(save({.enabled = true, .groups = {conditions.groups[0], wired}}).error(),
                 PolicyError::Unsupported);
        QCOMPARE(readPolicy().tunnels[0].conditions, conditions);

        QVERIFY(save({}));
        QCOMPARE(readPolicy().tunnels[0].conditions, Conditions());
        // Now nothing tells how old it is, but it says no itself.
        QCOMPARE(save({.enabled = true, .groups = {wired}}).error(), PolicyError::Invalid);
        QVERIFY(save(conditions));
        QCOMPARE(readPolicy().tunnels[0].conditions, conditions);
    }

    void importsATunnel() {
        connectTo(u"logged-in"_s);
        const auto preview = valueOf(m_client->previewImport(configuration));
        QCOMPARE(preview.endpointHost, u"192.0.2.1"_s);
        QCOMPARE(preview.dnsSearch, QStringList{u"home.arpa"_s});
        QCOMPARE(preview.ignored,
                 (QList<networks::IgnoredSetting>{{u"Interface"_s, u"Table"_s, 5}}));
        networks::ImportConfirmation confirmation{.draftId = preview.draftId,
                                                  .routedRanges = {{u"10.99.0.0/25"_s}}};
        QVERIFY(waitFor(m_client->confirmImport(confirmation)));
        const auto policy = readPolicy();
        QCOMPARE(policy.tunnels.size(), 1);
        QCOMPARE(policy.tunnels[0].routedRanges, QStringList{u"10.99.0.0/25"_s});
        QCOMPARE(policy.tunnels[0].enabled, false);
        QCOMPARE(waitFor(m_client->confirmImport(confirmation)).error().problem,
                 ImportProblem::PreviewExpired);
        QVERIFY(waitFor(m_client->deleteTunnel(policy.snapshot)));
        QVERIFY(readPolicy().tunnels.isEmpty());
    }

    void previewsTheForm() {
        connectTo(u"logged-in"_s);
        const networks::ManualTunnel tunnel{
            .privateKey = u"GBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGBgYGFg="_s,
            .addresses = u"10.99.0.2/32"_s,
            .publicKey = u"KCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKGg="_s,
            .allowedIps = u"10.99.0.0/24"_s,
            .endpoint = u"vpn.example.net:51820"_s};
        const auto preview = valueOf(m_client->previewManualImport(tunnel));
        QCOMPARE(preview.endpointHost, u"vpn.example.net"_s);
        QVERIFY(waitFor(m_client->cancelImport(preview.draftId)));
        QCOMPARE(m_service->takeRequest(u"CancelHomeImport"_s),
                 (QJsonObject{{u"id"_s, preview.draftId}}));
        QCOMPARE(waitFor(m_client->confirmImport({.draftId = preview.draftId})).error().problem,
                 ImportProblem::PreviewExpired);
    }

    void tellsWhyAnImportFails() {
        connectTo(u"logged-in"_s);
        const auto problem = [this](const QByteArray &text) {
            return waitFor(m_client->previewImport(text)).error();
        };
        QByteArray wrongKey = configuration;
        wrongKey.replace("GBgYGBgY", "");
        QCOMPARE(problem(wrongKey),
                 (networks::ImportError{ImportProblem::InvalidSetting, u"PrivateKey"_s}));
        QCOMPARE(problem("vpn://x").problem, ImportProblem::LinkDamaged);
        QCOMPARE(problem("https://x").problem, ImportProblem::SubscriptionLink);
        QCOMPARE(problem(QByteArray(65 * 1024, 'x')).problem, ImportProblem::InputTooLarge);
        m_service->failNext(u"PreviewHomeImport"_s, u"UNAVAILABLE"_s, u"PrivateKey = canary"_s);
        QCOMPARE(problem(configuration), (networks::ImportError{ImportProblem::Unavailable, {}}));
    }

    // Somebody else changes the settings between preview and confirmation.
    void keepsAnImportWhenTheSettingsChange() {
        connectTo(u"tunnel-saved"_s);
        auto draftId = valueOf(m_client->previewImport(configuration)).draftId;
        auto policy = readPolicy();
        policy.enabled = true;
        QVERIFY(waitFor(m_client->setPolicy(policy)));
        QVERIFY(waitFor(m_client->confirmImport({.draftId = draftId})));

        // The tunnel itself: a second try replaces the other change.
        draftId = valueOf(m_client->previewImport(configuration)).draftId;
        m_service->control(
            u"change_settings"_s,
            {{u"value"_s, QJsonObject{{u"local_network_access"_s,
                                       QJsonObject{{u"home_tunnels"_s, QJsonArray()}}}}}});
        QCOMPARE(waitFor(m_client->confirmImport({.draftId = draftId})).error().problem,
                 ImportProblem::PolicyChanged);
        QVERIFY(waitFor(m_client->confirmImport({.draftId = draftId})));
        QCOMPARE(waitFor(m_client->confirmImport({.draftId = draftId})).error().problem,
                 ImportProblem::PreviewExpired);
    }

    void doesNotDeleteATunnelThatSplitDnsNeeds() {
        connectTo(u"split-dns"_s);
        QCOMPARE(waitFor(m_client->deleteTunnel(readPolicy().snapshot)).error(),
                 networks::DeleteTunnelError::InUseBySplitDns);
    }

    void usesTheTools() {
        connectTo(u"split-dns"_s);
        const auto route = valueOf(m_client->inspectPingRoute(u"10.8.0.7"_s));
        QCOMPARE(route.kind, networks::RouteKind::WireGuard);
        QCOMPARE(route.range, u"10.8.0.0/24"_s);
        QCOMPARE(waitFor(m_client->inspectPingRoute(u"nas"_s)).error(),
                 networks::ToolError::Failed);
        const auto answers = valueOf(m_client->runDnsCheck(u"nas.home.arpa"_s));
        QCOMPARE(answers.size(), 2);
        QCOMPARE(answers[0].server, u"10.8.0.1"_s);
        QCOMPARE(answers[0].route.suffix, u"home.arpa"_s);
        QCOMPARE(answers[1].ipv6, true);
    }

    void learnsWhatTheServiceKnows() {
        connectTo(u"logged-in"_s);
        using enum NetworkFeature;
        for (const auto feature : {ImportTunnel, DeleteTunnel, Ping, DnsCheck})
            QCOMPARE(waitFor(m_client->probeSupport(feature)), networks::Supported::Yes);
        m_service->failNext(u"RunDnsCheck"_s, u"UNAVAILABLE"_s);
        QCOMPARE(waitFor(m_client->probeSupport(DnsCheck)), networks::Supported::Unknown);

        QSignalSpy seen(m_client.get(), &DaemonClient::supportSeen);
        waitFor(m_client->inspectPingRoute(u"10.0.0.1"_s));
        waitFor(m_client->inspectPingRoute(u"nas"_s)); // says nothing
        m_service->showScene(u"old-service"_s);
        waitFor(m_client->runDnsCheck(u"nas"_s));
        QCOMPARE(seen, (QList<QVariantList>{{QVariant::fromValue(Ping), true},
                                            {QVariant::fromValue(DnsCheck), false}}));
        for (const auto feature : {ImportTunnel, DeleteTunnel, Ping, DnsCheck})
            QCOMPARE(waitFor(m_client->probeSupport(feature)), networks::Supported::No);
        QCOMPARE(waitFor(m_client->previewImport("x")).error().problem, ImportProblem::Unsupported);
        QCOMPARE(waitFor(m_client->confirmImport({})).error().problem, ImportProblem::Unsupported);
        QCOMPARE(waitFor(m_client->deleteTunnel(readPolicy().snapshot)).error(),
                 networks::DeleteTunnelError::Unsupported);
        QCOMPARE(waitFor(m_client->setPolicy(readPolicy())).error(),
                 networks::PolicyError::Unsupported);
    }

    void handsOverMessageAndDetailsOfOtherErrors() {
        connectTo(u"logged-in"_s);
        m_service->control(u"fail"_s, {{u"call"_s, u"SetAllowLan"_s},
                                       {u"code"_s, u"INTERNAL"_s},
                                       {u"message"_s, u"Can't write 100%"_s},
                                       {u"details"_s, u"a2V5"_s}});
        QCOMPARE(waitFor(m_client->setAllowLan(true)).error(),
                 (CallError{StatusCode::Internal, u"Can't write 100%"_s, "key"}));
        QCOMPARE(waitFor(m_client->listDevices(u"1"_s)).error().code, StatusCode::Unauthenticated);
    }

    void takesAUselessAnswerForAnError() {
        connectTo(u"logged-in"_s);
        m_service->control(u"answer"_s, {{u"call"_s, u"GetSettings"_s},
                                         {u"type"_s, u"Settings"_s},
                                         {u"value"_s, QJsonObject()}});
        QCOMPARE(waitFor(m_client->getSettings()).error().code, StatusCode::Internal);
        m_service->control(u"answer"_s, {{u"call"_s, u"GetTunnelState"_s},
                                         {u"type"_s, u"TunnelState"_s},
                                         {u"value"_s, QJsonObject()}});
        QCOMPARE(waitFor(m_client->getTunnelState()).error().code, StatusCode::Internal);
    }

    // Neither a value nor the log has them, whatever the service says.
    void leaksNoKeys() {
        connectTo(u"tunnel-saved"_s);
        static QString log;
        log.clear();
        const auto before = qInstallMessageHandler(
            [](QtMsgType, const QMessageLogContext &, const QString &text) { log += text; });
        const QString canary = u"PrivateKey = canary"_s;
        for (const auto *call : {"PreviewHomeImport", "SetLocalNetworkAccess", "DeleteHomeTunnel",
                                 "ConfirmHomeImport", "InspectPingRoute", "RunDnsCheck"})
            m_service->failNext(QString::fromLatin1(call), u"INVALID_ARGUMENT"_s, canary);
        const auto import = waitFor(m_client->previewImport(configuration)).error();
        waitFor(m_client->setPolicy(readPolicy()));
        waitFor(m_client->deleteTunnel(readPolicy().snapshot));
        waitFor(m_client->confirmImport({.draftId = tunnelId}));
        waitFor(m_client->inspectPingRoute(u"10.0.0.1"_s));
        waitFor(m_client->runDnsCheck(u"nas"_s));
        qInstallMessageHandler(before);
        QCOMPARE(import, (networks::ImportError{ImportProblem::InvalidInput, {}}));
        QCOMPARE(log, QString());
    }

private:
    void connectTo(const QString &scene) {
        m_service->start(scene);
        m_client->open();
        QTRY_VERIFY(m_client->isConnected() && waitFor(m_client->getCurrentVersion()));
    }
    template <typename Value, typename Error>
    static Value valueOf(const QFuture<Result<Value, Error>> &answer) {
        const auto result = waitFor(answer);
        if constexpr (std::is_same_v<Error, CallError>) {
            if (!result)
                qFatal("The call fails: %ls", qUtf16Printable(result.error().message));
        } else if (!result) {
            qFatal("The call fails");
        }
        return result.value();
    }
    networks::Policy readPolicy() { return *valueOf(m_client->getSettings()).privateNetworks; }

    std::unique_ptr<FakeService> m_service;
    std::unique_ptr<DaemonClient> m_client;
};

QTEST_GUILESS_MAIN(CallsTest)
#include "tst_calls.moc"
