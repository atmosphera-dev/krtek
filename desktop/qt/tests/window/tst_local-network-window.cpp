// SPDX-License-Identifier: GPL-3.0-or-later
// "Local network sharing" and the editor of a rule as the user sees them. From
// test/e2e/mocked/private-networks.
#include "network-app.h"

#include <QClipboard>
#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString rulesSwitch = u"Local network rules"_s;
const QString excluded = u"Excluded apps skip local rules"_s;
const QString range = u"Local range"_s;
const QString wifiName = u"Wi-Fi name"_s;
const QString saveRule = u"Save rule"_s;
const QString notSaved = u"Not saved. The settings from before still apply."_s;
const QString changedElsewhere = u"This was also changed somewhere else. Your changes are still "
                                 "here. Save replaces the other change."_s;
const QString firstRule = u"00000000-0000-4000-8000-000000000001"_s;

QJsonObject status(const QString &forwarding, const QJsonArray &rules = {}) {
    return {{u"observer_available"_s, true},
            {u"forwarding"_s, forwarding},
            {u"current_wifi"_s, QJsonObject{{u"unknown"_s, u"NOT_ON_WIFI"_s}}},
            {u"local_guard"_s, u"LOCAL_GUARD_CLOSED"_s},
            {u"rules"_s, rules}};
}

QJsonObject onWifi(const QJsonObject &wifi) {
    auto all = status(u"ACTIVE"_s);
    all[u"current_wifi"_s] = wifi;
    return all;
}

QJsonArray storedRules(NetworkApp &app) {
    return app.service.control(u"settings"_s)[u"local_network_access"_s][u"rules"_s].toArray();
}

} // namespace

class LocalNetworkWindowTest : public QObject {
    Q_OBJECT

private slots:
    void addsARuleWithTheConnectedWifi() {
        NetworkApp app(u"rules"_s);
        app.sendStatus(u"local_network_status"_s,
                       onWifi({{u"ssid"_s, QString::fromLatin1(QByteArray("Burrow").toBase64())}}));
        app.open(Route::LocalNetworkSharing);
        app.open({u"Add rule"_s});
        QCOMPARE(app.focusName(), u"Add rule"_s);
        app.enter(u"Name"_s, u"Den"_s);
        app.enter(range, u"172.16.5.0/24"_s);
        app.push(u"Use connected Wi-Fi"_s);
        QTRY_COMPARE(app.valueOf(wifiName), u"Burrow"_s);
        app.push(saveRule);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        QTRY_VERIFY(app.pageText().contains(u"Den\n172.16.5.0/24\nWi-Fi: Burrow"_s));
    }

    void asksBeforeTheRulesGoOn() {
        NetworkApp app(u"logged-in"_s);
        app.open(Route::LocalNetworkSharing);
        QVERIFY(app.pageText().contains(u"Add a rule to choose local addresses."_s));
        app.push(rulesSwitch);
        QTRY_VERIFY(app.dialogText().contains(u"Enable local network rules?"_s));
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.dialogText(), QString());
        QVERIFY(!app.isOn(rulesSwitch));
        QCOMPARE(app.route(), Route::LocalNetworkSharing);
        app.push(rulesSwitch);
        QTRY_VERIFY(!app.dialogText().isEmpty());
        // It opens again right after Escape has closed it.
        app.press(Qt::Key_Escape);
        app.push(rulesSwitch);
        app.answer(u"Enable"_s);
        QTRY_VERIFY(app.isOn(rulesSwitch));
        app.push(rulesSwitch);
        QTRY_VERIFY(!app.isOn(rulesSwitch));
        QCOMPARE(app.dialogText(), QString());
    }

    void changesTheOtherSwitches() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.push(excluded);
        QTRY_VERIFY(!app.isOn(excluded));
        app.push(u"Bypass while connected"_s);
        QTRY_VERIFY(app.isOn(u"Bypass while connected"_s));
        QVERIFY(app.session.service.settings().allowLan);
    }

    void explainsHowItWorksInPlace() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        QVERIFY(!app.pageText().contains(u"fe80::/10"_s));
        app.push(u"How it works"_s);
        QVERIFY(app.pageText().contains(u"fe80::/10"_s));
        QVERIFY(app.isOn(u"How it works"_s));
        app.push(u"How it works"_s);
        QVERIFY(!app.pageText().contains(u"fe80::/10"_s));
    }

    void readsTheRangesInPairsWithTheKeyboard() {
        const auto help = u"How it works"_s;
        const auto bypass = u"Bypass while connected"_s;
        const QStringList ranges{u"10.0.0.0/8"_s,     u"172.16.0.0/12"_s, u"192.168.0.0/16"_s,
                                 u"169.254.0.0/16"_s, u"fe80::/10"_s,     u"fc00::/7"_s};
        for (const auto &size : bothSizes) {
            NetworkApp app(u"rules"_s);
            app.resize(size);
            app.open(Route::LocalNetworkSharing);
            QVERIFY(app.has(help, QAccessible::Button));
            QVERIFY(app.tabTo(help));
            auto *button = app.control(help);
            const auto header = button->mapToScene(QPointF());
            app.press(Qt::Key_Space);
            QTRY_VERIFY(app.has(u"Private IP ranges"_s, QAccessible::StaticText));
            QCOMPARE(app.focusName(), help);
            QCOMPARE(button->mapToScene(QPointF()), header);
            QList<QRectF> cells;
            for (const auto &range : ranges) {
                auto *item = app.control(range, QAccessible::StaticText);
                cells << item->mapRectToScene(item->boundingRect());
            }
            for (int row = 0; row < 3; ++row) {
                const auto &left = cells.at(2 * row);
                const auto &right = cells.at(2 * row + 1);
                QCOMPARE(left.top(), right.top());
                QCOMPARE(left.left(), cells.first().left());
                QCOMPARE(right.left(), cells.at(1).left());
                QVERIFY(left.right() < right.left());
                if (row)
                    QVERIFY(left.top() > cells.at(2 * row - 2).bottom());
            }
            app.press(Qt::Key_Tab);
            QTRY_COMPARE(app.focusName(), bypass);
            QVERIFY(app.has(bypass, QAccessible::CheckBox));
            const auto places = app.positions();
            app.press(Qt::Key_Space);
            QTRY_VERIFY(app.isOn(bypass));
            QCOMPARE(app.positions(), places);
            QCOMPARE(app.stickingOut(), QStringList());
            app.press(Qt::Key_Backtab);
            QTRY_COMPARE(app.focusName(), help);
            app.press(Qt::Key_Space);
            for (const auto &range : ranges)
                QVERIFY(!app.has(range));
        }
    }

    void movesNothingWhenTheStateChanges() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        const auto inactive = [](const QString &reason) {
            QJsonArray rules;
            for (const auto &id : {firstRule, QString(firstRule).replace(35, 1, u'2')})
                rules << QJsonObject{
                    {u"id"_s, id}, {u"state"_s, u"INACTIVE"_s}, {u"reason"_s, reason}};
            return rules;
        };
        const QList<QJsonObject> states{
            status(u"ACTIVE"_s),
            status(u"ACTIVE"_s, inactive(u"NO_ELIGIBLE_NETWORK"_s)),
            status(u"ACTIVE"_s, inactive(u"DIFFERENT_WIFI"_s)),
            status(u"ACTIVE"_s, inactive(u"OBSERVER_UNAVAILABLE"_s)),
            status(u"PAUSED_WHILE_CONNECTED"_s, inactive(u"WAITING_FOR_NETWORK_DETAILS"_s)),
            status(u"FAILED"_s, inactive(u"WIFI_NAME_UNKNOWN"_s)),
            status(u"NOT_AVAILABLE"_s, inactive(u"MULTIPLE_NETWORKS"_s)),
            status(u"OFF"_s)};
        for (const auto &size : bothSizes) {
            app.resize(size);
            app.scroll(0);
            const auto expected = app.positions();
            QVERIFY(expected.size() > 8);
            for (const auto &state : states) {
                app.sendStatus(u"local_network_status"_s, state);
                QCOMPARE(app.positions(), expected);
                QCOMPARE(app.stickingOut(), QStringList());
            }
        }
    }

    void saysWhyASwitchDidNotChange_data() {
        QTest::addColumn<QByteArray>("word");
        QTest::addColumn<QString>("text");
        QTest::newRow("no word") << QByteArray() << notSaved;
        QTest::newRow("disk full")
            << "not_saved_disk_full"_ba
            << u"Not saved: the disk is full. The settings from before still apply."_s;
        QTest::newRow("disk not writable")
            << "not_saved_disk_not_writable"_ba
            << u"Not saved: the disk can’t be written to. The settings from before still apply."_s;
        QTest::newRow("range used twice")
            << "range_used_twice"_ba
            << u"A routed range is already used by a local network rule."_s;
    }

    void saysWhyASwitchDidNotChange() {
        QFETCH(const QByteArray, word);
        QFETCH(const QString, text);
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        for (const auto &size : bothSizes) {
            app.resize(size);
            app.scroll(0);
            const auto before = app.positions();
            app.service.control(u"fail"_s, {{u"call"_s, u"SetLocalNetworkAccess"_s},
                                            {u"code"_s, u"INTERNAL"_s},
                                            {u"details"_s, QString::fromLatin1(word.toBase64())}});
            app.click(app.onPage(excluded));
            QTRY_VERIFY(app.pageText().contains(text));
            QVERIFY(app.isOn(excluded));
            app.scroll(0);
            QCOMPARE(app.positions(), before);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }

    void deletesARuleAfterAQuestion() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.push(u"Delete"_s, 2);
        QTRY_VERIFY(app.dialogText().contains(u"Delete “Shed”?"_s));
        app.answer(u"Cancel"_s);
        QTRY_COMPARE(app.dialogText(), QString());
        QCOMPARE(app.window.activeFocusItem(), app.onPage(u"Delete"_s, 2));
        QCOMPARE(storedRules(app).size(), 2);
        app.push(u"Delete"_s, 2);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(!app.pageText().contains(u"Shed"_s));
        QTRY_COMPARE(app.dialogText(), QString());
        QTRY_COMPARE(app.focusName(), u"Add rule"_s);
        QCOMPARE(storedRules(app).size(), 1);
    }

    void saysWhyARuleWasNotDeleted() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.push(u"Delete"_s);
        app.service.failNext(u"SetLocalNetworkAccess"_s, u"INTERNAL"_s);
        app.answer(u"Delete"_s);
        QTRY_VERIFY(app.dialogText().contains(notSaved));
        QVERIFY(!app.pageText().contains(notSaved));
        app.answer(u"Cancel"_s);
        QTRY_COMPARE(app.dialogText(), QString());
        QVERIFY(!app.pageText().contains(notSaved));
    }

    // One damaged rule doesn't lock the page, and can be repaired.
    void repairsADamagedRule() {
        NetworkApp app(u"invalid-policy"_s);
        app.open(Route::LocalNetworkSharing);
        const QString damaged = u"Damaged, so it is off. Edit or delete it."_s;
        QCOMPARE(app.pageText().count(damaged), 1);
        app.push(excluded);
        QTRY_VERIFY(!app.isOn(excluded));
        QVERIFY(app.pageText().contains(damaged));
        app.push(u"Edit"_s);
        QTRY_COMPARE(app.route(), Route::LocalNetworkRule);
        app.enter(u"Local range"_s, u"192.168.1.0/24"_s);
        app.push(saveRule);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        QTRY_VERIFY(!app.pageText().contains(damaged));
        QCOMPARE(app.policy().rules.first().ranges, QStringList{u"192.168.1.0/24"_s});
    }

    void deletesTheSecondOfTwoRulesWithOneId() {
        NetworkApp app(u"rule-twice"_s);
        app.open(Route::LocalNetworkSharing);
        const QString damaged = u"Damaged, so it is off. Delete it."_s;
        QCOMPARE(app.pageText().count(damaged), 1);
        QVERIFY(app.onPage(u"Edit"_s, 1)->isEnabled());
        QVERIFY(!app.onPage(u"Edit"_s, 3)->isEnabled());
        app.push(u"Delete"_s, 3);
        QVERIFY(app.dialogText().contains(u"Copy"_s));
        app.answer(u"Delete"_s);
        QTRY_COMPARE(app.policy().rules.size(), 2);
        QCOMPARE(app.policy().rules.first().name, u"Home"_s);
        QTRY_VERIFY(!app.pageText().contains(damaged));
        // The first one has the id for itself now, and can still be deleted.
        app.push(u"Delete"_s);
        QTRY_VERIFY(app.dialogText().contains(u"Home"_s));
        app.answer(u"Delete"_s);
        QTRY_COMPARE(app.policy().rules.size(), 1);
        QCOMPARE(app.policy().rules.first().name, u"Shed"_s);
    }

    void keepsAskingAboutAnotherRule() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.push(u"Delete"_s);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.answer(u"Delete"_s);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        app.answer(u"Cancel"_s);
        QTRY_COMPARE(app.dialogText(), QString());
        app.push(u"Delete"_s, 2);
        QTRY_VERIFY(app.dialogText().contains(u"Delete “Shed”?"_s));
        app.service.release(u"SetLocalNetworkAccess"_s);
        QTRY_VERIFY(!app.pageText().contains(u"Home"_s));
        QVERIFY(app.dialogText().contains(u"Delete “Shed”?"_s));
    }

    void refusesWrongValues() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkRule);
        app.enter(range, u"192.168.1.23/24"_s);
        QVERIFY(app.pageText().contains(u"Enter a network and prefix length"_s));
        QVERIFY(!app.onPage(u"Add range"_s)->isEnabled());
        const auto button = app.onPage(saveRule)->mapToScene(QPointF());
        app.push(saveRule);
        QCOMPARE(app.errorText(), u"Check the name, local addresses and Wi-Fi names. Use "
                                  "192.168.1.0/24 instead."_s);
        QCOMPARE(app.onPage(saveRule)->mapToScene(QPointF()), button);
        app.enter(range, u"192.168.1.0/24"_s);
        QCOMPARE(app.errorText(), QString());
        app.push(saveRule);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void splitsAPastedList() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkRule);
        QVERIFY(!app.onPage(u"Remove range 1"_s)->isEnabled());
        app.push(range);
        QGuiApplication::clipboard()->setText(u"192.168.1.0/24\n10.0.0.0/8, fd00::/8\n"_s);
        app.press(Qt::Key_V, Qt::ControlModifier);
        QCOMPARE(app.valueOf(range, 3), u"fd00::/8"_s);
        app.push(u"Add range"_s);
        QCOMPARE(app.window.activeFocusItem(), app.onPage(range, 4));
        QVERIFY(!app.onPage(u"Add range"_s)->isEnabled());
        app.push(u"Remove range 2"_s);
        QCOMPARE(app.valueOf(range, 2), u"fd00::/8"_s);
        QCOMPARE(app.window.activeFocusItem(), app.onPage(range, 2));
    }

    void savesANameThatIsNoTextUnchanged() {
        NetworkApp app(u"rules"_s);
        auto rule = storedRules(app).first().toObject();
        rule[u"ssid_ids"_s] =
            QJsonArray{QString::fromLatin1(QByteArray::fromHex("ff00fe").toBase64())};
        app.changePolicy({{u"rules"_s, QJsonArray{rule}}});
        app.open(Route::LocalNetworkSharing);
        QVERIFY(app.pageText().contains(u"Wi-Fi: ff00fe"_s));
        app.open({u"Edit"_s});
        QCOMPARE(app.valueOf(wifiName), u"ff00fe"_s);
        app.enter(u"Name"_s, u"Attic"_s);
        app.push(saveRule);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        const auto stored = storedRules(app).first().toObject();
        QCOMPARE(stored[u"name"_s].toString(), u"Attic"_s);
        QCOMPARE(stored[u"ssid_ids"_s], rule[u"ssid_ids"_s]);
    }

    void fillsInTheWifiOnlyWhenItIsKnown() {
        NetworkApp app(u"rules"_s);
        app.sendStatus(u"local_network_status"_s, status(u"ACTIVE"_s));
        app.open(Route::LocalNetworkRule);
        app.enter(range, u"192.168.1.0/24"_s);
        app.push(u"Use connected Wi-Fi"_s);
        QTRY_VERIFY(app.pageText().contains(u"Not connected to Wi-Fi"_s));
        // An empty name is refused, so that the rule isn't saved for every network by accident.
        QCOMPARE(app.valueOf(wifiName), QString());
        app.push(saveRule);
        QVERIFY(!app.errorText().isEmpty());
        app.push(u"Remove Wi-Fi name"_s);
        QVERIFY(!app.has(wifiName));
        QCOMPARE(app.focusName(), u"Add Wi-Fi name"_s);

        app.sendStatus(u"local_network_status"_s, onWifi({{u"unknown"_s, u"PENDING"_s}}));
        app.push(u"Use connected Wi-Fi"_s);
        QTRY_VERIFY(app.pageText().contains(u"Waiting for the Wi-Fi name"_s));
        const auto before = app.onPage(u"Enable rule"_s)->mapToScene(QPointF());
        app.sendStatus(u"local_network_status"_s,
                       onWifi({{u"ssid"_s, QString::fromLatin1(QByteArray("Shed").toBase64())}}));
        QTRY_COMPARE(app.valueOf(wifiName), u"Shed"_s);
        QVERIFY(!app.pageText().contains(u"Waiting for the Wi-Fi name"_s));
        QCOMPARE(app.onPage(u"Enable rule"_s)->mapToScene(QPointF()), before);
    }

    void removingANameGoesToTheNextOne() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkRule);
        for (int i = 1; i <= 16; ++i) {
            app.push(u"Add Wi-Fi name"_s);
            app.enter(wifiName, u"Net %1"_s.arg(i), i);
        }
        QVERIFY(!app.onPage(u"Add Wi-Fi name"_s)->isEnabled());
        app.push(u"Remove Wi-Fi name"_s, 2);
        QCOMPARE(app.valueOf(wifiName, 2), u"Net 3"_s);
        QCOMPARE(app.window.activeFocusItem(), app.onPage(wifiName, 2));
        app.push(u"Remove Wi-Fi name"_s, 15);
        QCOMPARE(app.window.activeFocusItem(), app.onPage(wifiName, 14));
        QVERIFY(app.onPage(u"Add Wi-Fi name"_s)->isEnabled());
    }

    void asksBeforeChangesAreLost() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.open({u"Edit"_s});
        QCOMPARE(app.valueOf(u"Name"_s), u"Home"_s);
        // Without changes there is nothing to ask.
        app.click(u"Back"_s);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        app.open({u"Edit"_s});
        app.enter(u"Name"_s, u"Den"_s);
        const QList<std::function<void()>> ways{
            [&] { app.click(u"Back"_s); }, [&] { app.press(Qt::Key_Escape); },
            [&] { app.push(u"Cancel"_s); }, [&] { app.click(u"Settings"_s, QAccessible::Button); },
            [&] { app.click(app.items(u"AccountButton"_s).first()); }};
        for (const auto &leave : ways) {
            leave();
            QTRY_VERIFY(app.dialogText().contains(u"Discard changes?"_s));
            app.answer(u"Keep editing"_s);
            QTRY_COMPARE(app.dialogText(), QString());
            QCOMPARE(app.valueOf(u"Name"_s), u"Den"_s);
        }
        app.click(u"Settings"_s, QAccessible::Button);
        app.answer(u"Discard"_s);
        QTRY_COMPARE(app.route(), Route::Settings);
        QCOMPARE(storedRules(app).first()[u"name"_s].toString(), u"Home"_s);
    }

    void asksBeforeItReplacesAnotherChange() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.open({u"Edit"_s});
        app.enter(u"Name"_s, u"Den"_s);
        auto rules = storedRules(app);
        auto rule = rules.first().toObject();
        rule[u"enabled"_s] = false;
        rules[0] = rule;
        app.changePolicy({{u"rules"_s, rules}});
        app.push(saveRule);
        QTRY_COMPARE(app.errorText(), changedElsewhere);
        QCOMPARE(app.valueOf(u"Name"_s), u"Den"_s);
        QCOMPARE(storedRules(app).first()[u"name"_s].toString(), u"Home"_s);
        app.push(saveRule);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        QCOMPARE(storedRules(app).first()[u"name"_s].toString(), u"Den"_s);
        QCOMPARE(storedRules(app).size(), 2);
    }

    void keepsWhatWasTypedWhenTheServiceStaysAway() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        app.open({u"Edit"_s});
        app.enter(u"Name"_s, u"Den"_s);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.push(saveRule);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        // Nobody leaves in the middle of it.
        app.click(u"Settings"_s, QAccessible::Button);
        app.press(Qt::Key_Escape);
        QCOMPARE(app.dialogText(), QString());
        QCOMPARE(app.route(), Route::LocalNetworkRule);
        app.service.kill();
        QTRY_COMPARE_WITH_TIMEOUT(
            app.errorText(), u"Krtek’s service does not answer. This may not be saved."_s, 30000);
        QCOMPARE(app.valueOf(u"Name"_s), u"Den"_s);
        app.push(u"Cancel"_s);
        app.answer(u"Discard"_s);
        QTRY_COMPARE(app.route(), Route::Launch);
    }

    void saysWhenLeavingANetworkIsNoticedLate() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        const auto guarded = [](const QString &guard) {
            auto all = status(u"ACTIVE"_s);
            all[u"local_guard"_s] = guard;
            return all;
        };
        app.sendStatus(u"local_network_status"_s, guarded(u"LOCAL_GUARD_CLOSED"_s));
        for (const auto &size : bothSizes) {
            app.resize(size);
            app.sendStatus(u"local_network_status"_s, guarded(u"LOCAL_GUARD_CLOSED"_s));
            QVERIFY(!app.pageText().contains(u"Best effort"_s));
            const auto expected = app.positions();
            for (const auto &guard :
                 {u"LOCAL_GUARD_BEST_EFFORT"_s, u"LOCAL_GUARD_SEVERAL_CABLES"_s}) {
                app.sendStatus(u"local_network_status"_s, guarded(guard));
                QTRY_VERIFY(app.pageText().contains(u"Best effort"_s));
                QCOMPARE(app.positions(), expected);
            }
        }
    }

    void addsARuleWithoutAMouse() {
        NetworkApp app(u"rules"_s);
        app.open(Route::LocalNetworkSharing);
        QVERIFY(app.tabTo(u"Add rule"_s));
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::LocalNetworkRule);
        QVERIFY(app.tabTo(u"Name"_s));
        app.type(u"Lab"_s);
        app.press(Qt::Key_Tab);
        app.type(u"172.16.5.0/24"_s);
        QVERIFY(app.tabTo(saveRule));
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        QTRY_VERIFY(app.pageText().contains(u"Lab"_s));
    }

    void showsLongNamesInside() {
        NetworkApp app(u"long-names"_s);
        app.open(Route::LocalNetworkSharing);
        for (const auto &size : bothSizes) {
            app.resize(size);
            QCOMPARE(app.stickingOut(), QStringList());
        }
        app.open({u"Edit"_s});
        for (const auto &size : bothSizes) {
            app.resize(size);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }
};

QTEST_MAIN(LocalNetworkWindowTest)
#include "tst_local-network-window.moc"
