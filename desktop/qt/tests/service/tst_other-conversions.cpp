// SPDX-License-Identifier: GPL-3.0-or-later
// Account, servers and versions.
#include "account-conversions.h"
#include "relay-conversions.h"
#include "version-conversions.h"

#include <QTest>
#include <QTimeZone>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;

namespace {

const QDateTime moment(QDate(2027, 3, 1), QTime(12, 30), QTimeZone::UTC);

google::protobuf::Timestamp timestamp() {
    google::protobuf::Timestamp timestamp;
    timestamp.setSeconds(moment.toSecsSinceEpoch());
    return timestamp;
}

rpc::Device device() {
    rpc::Device device;
    device.setId_proto(u"id"_s);
    device.setName(u"happy mole"_s);
    device.setPubkey("canary");
    device.setCreated(timestamp());
    return device;
}

rpc::DeviceState loggedIn() {
    rpc::AccountAndDevice both;
    both.setAccountNumber(u"1234"_s);
    both.setDevice(device());
    rpc::DeviceState state;
    state.setState(rpc::DeviceState::State::LOGGED_IN);
    state.setDevice(both);
    return state;
}

const account::Device happyMole{u"id"_s, u"happy mole"_s, moment};

} // namespace

class OtherConversionsTest : public QObject {
    Q_OBJECT

private slots:
    void readsTheDevice() {
        const account::DeviceState expected{account::Login::LoggedIn, u"1234"_s, happyMole};
        QCOMPARE(readDeviceState(loggedIn()), expected);
        rpc::DeviceState state;
        state.setState(rpc::DeviceState::State::LOGGED_OUT);
        QCOMPARE(readDeviceState(state)->login, account::Login::LoggedOut);
        state.setState(rpc::DeviceState::State::REVOKED);
        QCOMPARE(readDeviceState(state)->login, account::Login::Revoked);
        state.setState(rpc::DeviceState::State(9));
        QCOMPARE(readDeviceState(state)->login, account::Login::Unknown);
        // Logged in without an account is no state, and neither is a device without its date.
        QVERIFY(!readDeviceState({}));
        QVERIFY(!readDevices({device(), {}}));
        QCOMPARE(readDevices({device()}), QList{happyMole});
        rpc::RemoveDeviceEvent event;
        event.setAccountNumber(u"1234123412341234"_s);
        event.setNewDeviceList({device()});
        QCOMPARE(readDeviceList(event), (account::DeviceList{.accountNumber = u"1234123412341234"_s,
                                                             .devices = {happyMole}}));
        event.setNewDeviceList({device(), {}});
        QVERIFY(!readDeviceList(event));
    }

    void readsDeviceEvents() {
        using From = rpc::DeviceEvent::Cause;
        using To = account::DeviceEventCause;
        rpc::DeviceEvent event;
        QVERIFY(!readDeviceEvent(event));
        event.setNewState(loggedIn());
        const QList<std::pair<From, To>> causes{
            {From::LOGGED_IN, To::LoggedIn},     {From::LOGGED_OUT, To::LoggedOut},
            {From::REVOKED, To::Revoked},        {From::UPDATED, To::Updated},
            {From::ROTATED_KEY, To::RotatedKey}, {From(9), To::Unknown}};
        for (const auto &[from, to] : causes) {
            event.setCause(from);
            QCOMPARE(readDeviceEvent(event)->cause, to);
            QCOMPARE(readDeviceEvent(event)->state.accountNumber, u"1234"_s);
        }
        QCOMPARE(deviceEventFor({.login = account::Login::LoggedIn}).cause, To::LoggedIn);
        QCOMPARE(deviceEventFor({.login = account::Login::LoggedOut}).cause, To::LoggedOut);
        QCOMPARE(deviceEventFor({.login = account::Login::Revoked}).cause, To::Revoked);
    }

    void readsTheTimeOfTheAccount() {
        QVERIFY(!readExpiry({}));
        rpc::AccountData data;
        data.setExpiry(timestamp());
        QCOMPARE(readExpiry(data), moment);
        rpc::VoucherSubmission submission;
        submission.setNewExpiry(timestamp());
        QVERIFY(!readVoucher(submission));
        submission.setSecondsAdded(3600);
        QCOMPARE(readVoucher(submission), (account::Voucher{moment, 3600}));
    }

    void namesTheErrorsOfTheAccount() {
        using enum StatusCode;
        const auto login = [](StatusCode code) { return loginError({.code = code}); };
        QCOMPARE(login(ResourceExhausted), account::LoginError::TooManyDevices);
        QCOMPARE(login(Unauthenticated), account::LoginError::InvalidAccount);
        QCOMPARE(login(NoConnection), account::LoginError::Communication);
        const auto data = [](StatusCode code) { return accountDataError({.code = code}); };
        QCOMPARE(data(Unauthenticated), account::AccountDataError::InvalidAccount);
        QCOMPARE(data(Unavailable), account::AccountDataError::Communication);
        const auto voucher = [](StatusCode code) { return voucherError({.code = code}); };
        QCOMPARE(voucher(NotFound), account::VoucherError::Invalid);
        QCOMPARE(voucher(ResourceExhausted), account::VoucherError::AlreadyUsed);
        QCOMPARE(voucher(Unknown), account::VoucherError::Failed);
        // From test/unit/delete-account.spec.ts.
        const auto deletion = [](StatusCode code) { return deletionError({.code = code}); };
        QCOMPARE(deletion(InvalidArgument), account::DeletionError::NumberDiffers);
        QCOMPARE(deletion(Unavailable), account::DeletionError::Unreachable);
        QCOMPARE(deletion(DeadlineExceeded), account::DeletionError::MayBeDeleted);
        QCOMPARE(deletion(Unknown), account::DeletionError::Failed);
    }

    void readsTheServers() {
        rpc::Relay::WireguardEndpoint::Quic quic;
        quic.setDomain(u"quic.example"_s);
        quic.setToken(u"token"_s);
        quic.setAddrIn({u"192.0.2.9"_s});
        rpc::Relay::WireguardEndpoint endpoint;
        endpoint.setPublicKey("canary");
        endpoint.setDaita(true);
        endpoint.setLwo(true);
        endpoint.setQuic(quic);
        rpc::Relay relay;
        relay.setHostname(u"se-got-wg-001"_s);
        relay.setProvider(u"31173"_s);
        relay.setIpv4AddrIn(u"192.0.2.1"_s);
        relay.setActive(true);
        relay.setOwned(true);
        relay.setIncludeInCountry(true);
        relay.setWeight(QtProtobuf::fixed64(100));
        relay.setEndpointData(endpoint);
        rpc::RelayListCity city;
        city.setName(u"Gothenburg"_s);
        city.setCode(u"got"_s);
        city.setLatitude(57.5);
        city.setRelays({relay});
        rpc::RelayListCountry country;
        country.setName(u"Sweden"_s);
        country.setCode(u"se"_s);
        country.setCities({city});
        rpc::PortRange range;
        range.setFirst(53);
        range.setLast(60);
        rpc::WireguardEndpointData data;
        data.setPortRanges({range});
        data.setUdp2tcpPorts({80, 443});
        rpc::RelayList list;
        list.setCountries({country});
        list.setEndpointData(data);

        const relays::Relay expected{
            .hostname = u"se-got-wg-001"_s,
            .provider = u"31173"_s,
            .ipv4 = u"192.0.2.1"_s,
            .includeInCountry = true,
            .active = true,
            .owned = true,
            .weight = 100,
            .daita = true,
            .lwo = true,
            .quic = relays::Quic{u"quic.example"_s, u"token"_s, {u"192.0.2.9"_s}}};
        QCOMPARE(readRelayList(list),
                 (relays::RelayList{.countries = {{.name = u"Sweden"_s,
                                                   .code = u"se"_s,
                                                   .cities = {{.name = u"Gothenburg"_s,
                                                               .code = u"got"_s,
                                                               .latitude = 57.5,
                                                               .relays = {expected}}}}},
                                    .portRanges = {{53, 60}},
                                    .udp2tcpPorts = {80, 443}}));
    }

    void writesAndReadsLocations() {
        for (const relays::LocationChoice &location :
             {relays::LocationChoice(), relays::LocationChoice({.customList = u"list"_s}),
              relays::LocationChoice({.country = u"se"_s}),
              relays::LocationChoice({.country = u"se"_s, .city = u"got"_s}),
              relays::LocationChoice(
                  {.country = u"se"_s, .city = u"got"_s, .hostname = u"se-got-wg-001"_s})})
            QCOMPARE(readLocation(writeLocation(location)), location);
        QVERIFY(!writeLocation(relays::LocationId{.country = u"se"_s}).location().hasCity());
    }

    void writesAndReadsCustomLists() {
        const relays::CustomList list{
            .id = u"id"_s,
            .name = u"Nordic"_s,
            .locations = {{.country = u"se"_s}, {.country = u"no"_s, .city = u"osl"_s}}};
        rpc::CustomListSettings lists;
        lists.setCustomLists({writeCustomList(list)});
        QCOMPARE(readCustomLists(lists), QList{list});
        const auto added = writeNewCustomList(list);
        QCOMPARE(added.name(), u"Nordic"_s);
        QCOMPARE(added.locations(), writeCustomList(list).locations());
    }

    void writesAQuestionAboutServers() {
        const relays::EntryQuery entry{
            .general = {.location = relays::LocationId{.country = u"se"_s},
                        .providers = {u"31173"_s},
                        .ownership = relays::Ownership::Rented},
            .obfuscation = {.mode = settings::ObfuscationMode::Quic},
            .daita = true,
            .ipVersion = relays::IpVersion::V6};
        const auto single = writeQuery({.kind = relays::QueryKind::SingleHop, .entry = entry});
        QVERIFY(single.hasSinglehop());
        const auto &constraints = single.singlehop();
        QCOMPARE(constraints.generalConstraints().location().location().country(), u"se"_s);
        QCOMPARE(constraints.generalConstraints().providers().value(0).name(), u"31173"_s);
        QCOMPARE(constraints.generalConstraints().ownership(), rpc::Ownership::RENTED);
        QCOMPARE(constraints.obfuscationSettings().selectedObfuscation(),
                 rpc::ObfuscationSettings::SelectedObfuscation::QUIC);
        QVERIFY(constraints.daitaSettings().enabled());
        QCOMPARE(constraints.ipVersion(), rpc::IpVersion::V6);

        QVERIFY(writeQuery({.kind = relays::QueryKind::AutoHop}).hasAutohop());
        const relays::ExitQuery exit{.providers = {u"xtom"_s}};
        const auto first =
            writeQuery({.kind = relays::QueryKind::MultihopEntry, .entry = entry, .exit = exit});
        QCOMPARE(first.entry().entry(), constraints);
        QCOMPARE(first.entry().exit().providers().value(0).name(), u"xtom"_s);
        QVERIFY(!first.entry().exit().hasLocation());
        QVERIFY(writeQuery({.kind = relays::QueryKind::MultihopExit}).hasExit());
    }

    void readsWhichServersFit() {
        selector::Relay relay;
        relay.setHostname(u"a"_s);
        selector::Metadata metadata;
        metadata.setNeedsOtherEntry(true);
        selector::MatchingRelay match;
        match.setRelay(relay);
        match.setMetadata(metadata);
        selector::IncompatibleConstraints why;
        why.setPort(true);
        why.setConflictWithOtherHop(true);
        selector::DiscardedRelay discard;
        discard.setRelay(relay);
        discard.setWhy(why);
        selector::RelayPartitions partitions;
        partitions.setMatches({match, {}});
        partitions.setDiscards({discard, {}});
        QCOMPARE(
            readPartitions(partitions),
            (relays::Partitions{
                .matches = {{u"a"_s, true}},
                .discards = {{.hostname = u"a"_s, .port = true, .conflictWithOtherHop = true}}}));
    }

    void readsNewerVersions() {
        rpc::AppVersionInfo info;
        QCOMPARE(readVersionInfo(info), (versions::VersionInfo{.supported = false}));
        rpc::SuggestedUpgrade upgrade;
        upgrade.setVersion(u"2027.1"_s);
        upgrade.setChangelog(u"One\n[macOS] Two"_s);
        info.setSupported(true);
        info.setSuggestedUpgrade(upgrade);
        QCOMPARE(readVersionInfo(info),
                 (versions::VersionInfo{true, versions::Upgrade{u"2027.1"_s, {u"One"_s}, {}}}));
    }

    void readsTheProgressOfAnUpgrade() {
        using versions::UpgradeStep;
        const auto step = [](auto change) {
            rpc::AppUpgradeEvent event;
            change(event);
            return readUpgradeEvent(event).step;
        };
        QCOMPARE(step([](auto &) {}), UpgradeStep::Unknown);
        QCOMPARE(step([](auto &e) { e.setDownloadStarting({}); }), UpgradeStep::DownloadStarted);
        QCOMPARE(step([](auto &e) { e.setUpgradeAborted({}); }), UpgradeStep::Aborted);
        QCOMPARE(step([](auto &e) { e.setVerifyingInstaller({}); }),
                 UpgradeStep::VerifyingInstaller);
        QCOMPARE(step([](auto &e) { e.setVerifiedInstaller({}); }), UpgradeStep::VerifiedInstaller);

        google::protobuf::Duration timeLeft;
        timeLeft.setSeconds(7);
        rpc::AppUpgradeDownloadProgress progress;
        progress.setServer(u"cdn.example"_s);
        progress.setProgress(40);
        rpc::AppUpgradeEvent event;
        event.setDownloadProgress(progress);
        QCOMPARE(readUpgradeEvent(event), (versions::UpgradeEvent{.step = UpgradeStep::Downloading,
                                                                  .server = u"cdn.example"_s,
                                                                  .progress = 40}));
        progress.setTimeLeft(timeLeft);
        event.setDownloadProgress(progress);
        QCOMPARE(readUpgradeEvent(event).secondsLeft, 7);

        using From = rpc::AppUpgradeError::Error;
        using To = versions::UpgradeError;
        for (const auto &[from, to] : {std::pair(From::GENERAL_ERROR, To::General),
                                       std::pair(From::DOWNLOAD_FAILED, To::DownloadFailed),
                                       std::pair(From::VERIFICATION_FAILED, To::VerificationFailed),
                                       std::pair(From(9), To::General)}) {
            rpc::AppUpgradeError error;
            error.setError(from);
            event.setError(error);
            QCOMPARE(readUpgradeEvent(event),
                     (versions::UpgradeEvent{.step = UpgradeStep::Failed, .error = to}));
        }
    }
};

QTEST_GUILESS_MAIN(OtherConversionsTest)
#include "tst_other-conversions.moc"
