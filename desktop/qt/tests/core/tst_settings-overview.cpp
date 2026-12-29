// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/settings-groups.spec.ts.
#include "settings/settings-overview.h"

#include "network-fixtures.h"
#include "settings/settings-texts.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;
using networks::PolicyCondition;
using networks::fixtures::with;

namespace {

const Catalog catalog;
using enum OverviewGroup;
const QList<OverviewGroup> groups{Mullvad, WireGuard, Vpn, Tools, Application, Support};

OverviewInput everythingOn() {
    OverviewInput input{
        .hasAccount = true, .condition = PolicyCondition::Ready, .version = u"2026.5"_s};
    input.settings.allowLan = true;
    input.settings.relay = RelayChoice();
    input.settings.privateNetworks = networks::fixtures::policyWith(
        {}, {networks::fixtures::wireGuardTunnel()}, {.enabled = true});
    return input;
}

QList<OverviewRow> rows(const OverviewInput &input) {
    QList<OverviewRow> all;
    for (const auto group : groups)
        all << overviewRows(group, input, catalog);
    return all;
}

OverviewRow row(const QString &key, const OverviewInput &input = everythingOn()) {
    for (const auto &row : rows(input)) {
        if (row.key == key)
            return row;
    }
    qFatal("There is no row %ls", qUtf16Printable(key));
}

QStringList dimmed(const OverviewInput &input) {
    QStringList keys;
    for (const auto &row : rows(input)) {
        if (!row.isUsable)
            keys << row.key;
    }
    return keys;
}

} // namespace

class SettingsOverviewTest : public QObject {
    Q_OBJECT

private slots:
    void hasTheRowsOfTheDesign() {
        QList<QStringList> titles;
        for (const auto group : groups) {
            QStringList &inGroup = titles.emplace_back();
            for (const auto &row : overviewRows(group, everythingOn(), catalog))
                inGroup << row.title;
        }
        QCOMPARE(titles, (QList<QStringList>{
                             {u"Mullvad settings"_s, u"DAITA"_s, u"Multihop"_s, u"API access"_s},
                             {u"WireGuard settings"_s, u"Split DNS"_s},
                             {u"Split tunneling"_s, u"Local network sharing"_s,
                              u"Auto-connect & Lockdown mode"_s},
                             {u"Ping"_s, u"DNS check"_s},
                             {u"User interface settings"_s, u"App info"_s},
                             {u"Report a problem"_s, u"FAQs & Guides"_s, u"Privacy policy"_s}}));
    }

    void dimsWhatNeedsAnAccount() {
        QCOMPARE(dimmed(everythingOn()), QStringList());
        const auto loggedOut = with(everythingOn(), [](auto &input) { input.hasAccount = false; });
        QCOMPARE(rows(loggedOut).size(), rows(everythingOn()).size());
        QCOMPARE(dimmed(loggedOut), (QStringList{u"mullvad-settings"_s, u"daita"_s, u"multihop"_s,
                                                 u"split-tunneling"_s}));
    }

    void showsWhatIsOn() {
        const auto valueWith = [](const QString &key, auto change) {
            return row(key, with(everythingOn(), change)).value;
        };
        const auto same = [](auto &) {};
        QCOMPARE(valueWith(u"daita"_s, same), u"Off"_s);
        QCOMPARE(valueWith(u"daita"_s, [](auto &in) { in.settings.tunnelOptions.daita = true; }),
                 u"On"_s);
        QCOMPARE(valueWith(u"multihop"_s, same), u"When needed"_s);
        const auto setMultihop = [](Multihop multihop) {
            return [multihop](auto &in) { in.settings.relay = RelayChoice{.multihop = multihop}; };
        };
        QCOMPARE(valueWith(u"multihop"_s, setMultihop(Multihop::Always)), u"Always"_s);
        QCOMPARE(valueWith(u"multihop"_s, setMultihop(Multihop::Never)), u"Never"_s);
        QCOMPARE(
            valueWith(u"multihop"_s, [](auto &in) { in.settings.relay = CustomRelay{u"host"_s}; }),
            u"When needed"_s);
        QCOMPARE(valueWith(u"multihop"_s, [](auto &in) { in.settings.relay = {}; }), QString());
        QCOMPARE(valueWith(u"wireguard-settings"_s, same), u"On"_s);
        QCOMPARE(valueWith(u"wireguard-settings"_s,
                           [](auto &in) { in.settings.privateNetworks->tunnels.clear(); }),
                 QString());
        QCOMPARE(valueWith(u"split-dns"_s, same), u"On"_s);
        QCOMPARE(
            valueWith(u"split-dns"_s, [](auto &in) { in.settings.privateNetworks->splitDns = {}; }),
            u"Off"_s);
        QCOMPARE(valueWith(u"split-dns"_s,
                           [](auto &in) { in.condition = PolicyCondition::SplitDnsInvalid; }),
                 u"Needs attention"_s);
        QCOMPARE(valueWith(u"split-dns"_s,
                           [](auto &in) {
                               in.condition = PolicyCondition::Loading;
                               in.settings.privateNetworks.reset();
                           }),
                 QString());
        QCOMPARE(valueWith(u"local-network-sharing"_s, same), u"On"_s);
        QCOMPARE(valueWith(u"ping"_s, same), QString());
    }

    void showsTheVersionOrTheUpdate() {
        QCOMPARE(row(u"app-info"_s).subtitle, u"2026.5"_s);
        QCOMPARE(row(u"app-info"_s, with(everythingOn(), [](auto &in) { in.hasUpdate = true; }))
                     .subtitle,
                 u"Update available"_s);
    }

    void opensPagesAndTheBrowser() {
        QCOMPARE(std::get<Route>(row(u"ping"_s).target), Route::Ping);
        QCOMPARE(std::get<Route>(row(u"auto-connect"_s).target), Route::AutoConnect);
        QVERIFY(!row(u"ping"_s).opensBrowser());
        QVERIFY(row(u"report-a-problem"_s).opensBrowser());
        QCOMPARE(std::get<QUrl>(row(u"report-a-problem"_s).target).toString(),
                 u"https://github.com/atmosphera-dev/krtek/issues/new"_s);
        QCOMPARE(std::get<QUrl>(row(u"faqs-and-guides"_s).target).toString(),
                 u"https://github.com/atmosphera-dev/krtek/wiki"_s);
    }

    void saysWhatQuittingDoes() {
        QVERIFY(!quitDisconnects(home::Status::Disconnected, false));
        QVERIFY(quitDisconnects(home::Status::Disconnected, true));
        for (const auto status : {home::Status::Connected, home::Status::Connecting,
                                  home::Status::Blocked, home::Status::Error})
            QVERIFY(quitDisconnects(status, false));
    }

    void waitsForTheSettingsButNotWithoutAService() {
        QVERIFY(!canQuit(PolicyCondition::Loading, true, false));
        QVERIFY(canQuit(PolicyCondition::Loading, false, false));
        for (const auto condition : {PolicyCondition::Unreadable, PolicyCondition::Invalid,
                                     PolicyCondition::SplitDnsInvalid, PolicyCondition::Ready}) {
            QVERIFY(canQuit(condition, true, false));
            QVERIFY(!canQuit(condition, true, true));
        }
    }
};

QTEST_APPLESS_MAIN(SettingsOverviewTest)
#include "tst_settings-overview.moc"
