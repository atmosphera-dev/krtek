// SPDX-License-Identifier: GPL-3.0-or-later
// "Split DNS" as the user sees it. From test/e2e/mocked/private-networks.
#include "network-app.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;
using networks::SplitDnsPath;

namespace {

const QString useSplitDns = u"Use Split DNS"_s;
const QString edit = u"Edit Split DNS"_s;
const QString server = u"DNS server IP"_s;
const QString connection = u"Connection"_s;
const QString localNetwork = u"Local network"_s;
const QString localDirectly = u"Local network directly"_s;

QJsonObject status(const QString &splitDns) {
    return {{u"observer_available"_s, true},
            {u"forwarding"_s, u"OFF"_s},
            {u"current_wifi"_s, QJsonObject{{u"unknown"_s, u"NOT_ON_WIFI"_s}}},
            {u"split_dns"_s, splitDns}};
}

// What is chosen in a menu, or what it says without a choice.
QString chosen(NetworkApp &app, const QString &menu) {
    return QAccessible::queryAccessibleInterface(app.onPage(menu))->text(QAccessible::Description);
}

void openEditor(NetworkApp &app) {
    app.open(Route::SplitDns);
    app.open({edit});
}

} // namespace

class SplitDnsWindowTest : public QObject {
    Q_OBJECT

private slots:
    void needsAConnectionFirst() {
        NetworkApp app(u"logged-in"_s);
        app.open(Route::SplitDns);
        QVERIFY(app.pageText().contains(u"Set up a connection"_s));
        app.open({u"Import WireGuard tunnel"_s});
        QCOMPARE(app.route(), Route::WireGuardSettings);
        app.click(u"Back"_s);
        QTRY_COMPARE(app.route(), Route::SplitDns);
        app.open({u"Add local network rule"_s});
        app.enter(u"Name"_s, u"Home"_s);
        app.enter(u"Local range"_s, u"192.168.1.0/24"_s);
        app.push(u"Save rule"_s);
        QTRY_COMPARE(app.route(), Route::SplitDns);
        QTRY_VERIFY(app.pageText().contains(u"Save turns on Split DNS."_s));
        QCOMPARE(chosen(app, connection), localDirectly);
    }

    void setsItUpAndTurnsItOn() {
        NetworkApp app(u"rules"_s);
        app.open(Route::SplitDns);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        app.enter(u"Domain"_s, u"home.arpa"_s);
        QVERIFY(app.pageText().contains(u"Includes subdomains, like nas.home.arpa."_s));
        app.enter(server, u"192.168.1.1"_s);
        QVERIFY(chosen(app, localNetwork).startsWith(u"Home"_s));
        app.push(u"Save"_s);
        app.waitFor(useSplitDns);
        QVERIFY(app.isOn(useSplitDns));
        QVERIFY(app.pageText().contains(u"home.arpa"_s));
        QVERIFY(app.pageText().contains(u"192.168.1.1"_s));
        QCOMPARE(app.route(), Route::SplitDns);
        QVERIFY(app.policy().splitDns.enabled);
    }

    void saysWhyADnsServerIsBlockedWithoutMovingAnything() {
        NetworkApp app(u"split-dns"_s);
        app.open(Route::SplitDns);
        for (const auto &size : bothSizes) {
            app.showScene(u"split-dns"_s);
            app.resize(size);
            app.scroll(0);
            const auto before = app.positions();
            const QMap<QString, QString> scenes{
                {u"split-dns-blocked-same-domain"_s, u"it is also set for lab.home.arpa"_s},
                {u"split-dns-blocked-one-label"_s, u"would send it \"nas\""_s},
                {u"split-dns-blocked-earlier-lookups"_s,
                 u"earlier lookups could still reach it"_s}};
            for (const auto &[scene, text] : scenes.asKeyValueRange()) {
                app.showScene(scene);
                QTRY_VERIFY2(app.pageText().contains(text), qPrintable(app.pageText()));
                QCOMPARE(app.positions(), before);
                QCOMPARE(app.stickingOut(), QStringList());
            }
        }
        app.open(Route::Settings);
        QTRY_VERIFY(app.pageText().contains(u"Needs attention"_s));
    }

    void readsTheNotesAfterTheEditButton() {
        const QStringList notes{
            u"Away from home, Krtek won\u2019t ask any other DNS server."_s,
            u"DNS answers do not add local network rules. Use full names, like nas.lan; bare names "
            u"are not expanded."_s,
            u"Apps with their own secure DNS (for example Chrome) skip split DNS. Turn it off to "
            u"use it."_s};
        for (const auto &size : bothSizes) {
            NetworkApp app(u"split-dns"_s);
            app.resize(size);
            app.open(Route::SplitDns);
            QVERIFY(app.has(useSplitDns, QAccessible::CheckBox));
            QVERIFY(app.tabTo(useSplitDns));
            QVERIFY(app.has(edit, QAccessible::Button));
            QVERIFY(app.tabTo(edit));
            const auto places = app.positions();
            app.sendStatus(u"local_network_status"_s, status(u"SPLIT_DNS_FAILED"_s));
            QCOMPARE(app.positions(), places);
            QCOMPARE(app.focusName(), edit);
            auto *button = app.control(edit);
            const auto action = button->mapRectToScene(button->boundingRect());
            auto bottom = action.bottom();
            for (const auto &name : notes) {
                auto *note = app.control(name, QAccessible::StaticText);
                const auto rect = note->mapRectToScene(note->boundingRect());
                QVERIFY(rect.top() > bottom);
                QVERIFY(rect.left() > action.left());
                QVERIFY(rect.right() <= action.right());
                bottom = rect.bottom();
            }
            app.press(Qt::Key_Return);
            QTRY_COMPARE(app.route(), Route::SplitDnsEditor);
        }
    }

    void saysWhoIsAskedNowWithoutMovingAnything() {
        NetworkApp app(u"split-dns"_s);
        app.open(Route::SplitDns);
        for (const auto &size : bothSizes) {
            app.resize(size);
            app.showScene(u"split-dns"_s);
            app.scroll(0);
            QTRY_VERIFY(app.pageText().contains(u"Asked now: 10.8.0.1, through WireGuard"_s));
            const auto before = app.positions();
            app.showScene(u"split-dns-at-home"_s);
            QTRY_VERIFY(app.pageText().contains(
                u"Asked now: 192.168.1.1, this network\u2019s DNS server"_s));
            QCOMPARE(app.positions(), before);
            app.showScene(u"split-dns-at-home-public-dns"_s);
            QTRY_VERIFY(app.pageText().contains(u"Like other domains"_s));
            QCOMPARE(app.positions(), before);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }

    void movesNothingWhenItIsSwitchedOrFails() {
        NetworkApp app(u"split-dns"_s);
        app.open(Route::SplitDns);
        for (const auto &size : bothSizes) {
            app.resize(size);
            app.scroll(0);
            const auto before = app.positions();
            for (const auto &state : {u"SPLIT_DNS_CHANGING"_s, u"SPLIT_DNS_PORT_IN_USE"_s,
                                      u"SPLIT_DNS_FAILED"_s, u"SPLIT_DNS_ACTIVE"_s}) {
                app.sendStatus(u"local_network_status"_s, status(state));
                QCOMPARE(app.positions(), before);
                QCOMPARE(app.stickingOut(), QStringList());
            }
            app.click(app.onPage(useSplitDns));
            QTRY_VERIFY(!app.isOn(useSplitDns));
            QCOMPARE(app.positions(), before);
            app.click(app.onPage(useSplitDns));
            QTRY_VERIFY(app.isOn(useSplitDns));
            app.service.failNext(u"SetLocalNetworkAccess"_s, u"INTERNAL"_s);
            app.click(app.onPage(useSplitDns));
            QTRY_VERIFY(app.pageText().contains(u"Not saved"_s));
            QVERIFY(app.isOn(useSplitDns));
            QCOMPARE(app.positions(), before);
            app.click(app.onPage(useSplitDns));
            QTRY_VERIFY(!app.isOn(useSplitDns));
            app.click(app.onPage(useSplitDns));
            QTRY_VERIFY(app.isOn(useSplitDns));
        }
    }

    void choosesTheConnectionWithMouseAndKeyboard() {
        NetworkApp app(u"split-dns-both-ways"_s);
        openEditor(app);
        app.scroll(0);
        const auto before = app.positions();
        QCOMPARE(chosen(app, connection), u"Automatic"_s);
        app.click(app.onPage(connection));
        QTRY_COMPARE(app.options().size(), 3);
        app.choose(u"WireGuard tunnel"_s);
        QTRY_COMPARE(app.options().size(), 0);
        QCOMPARE(chosen(app, connection), u"WireGuard tunnel"_s);
        // It doesn't apply any more, and stays where it is.
        QVERIFY(!app.onPage(localNetwork)->isEnabled());
        app.scroll(0);
        QCOMPARE(app.positions(), before);

        app.onPage(connection)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Down);
        QTRY_COMPARE(app.options().size(), 3);
        // Escape closes the menu, and not the page.
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.options().size(), 0);
        QCOMPARE(app.dialogText(), QString());
        QCOMPARE(app.route(), Route::SplitDnsEditor);
        // The pointer still rests where it has chosen, and that is in the menu again.
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.options().size(), 3);
        app.press(Qt::Key_End);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(chosen(app, connection), localDirectly);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::SplitDns);
        QTRY_VERIFY(app.pageText().contains(localDirectly));
        QCOMPARE(app.policy().splitDns.path, SplitDnsPath::Local);
    }

    void refusesWrongValues() {
        NetworkApp app(u"split-dns-both-ways"_s);
        openEditor(app);
        const QString domain = u"Domain"_s;
        app.enter(domain, u"home arpa"_s);
        QVERIFY(app.pageText().contains(u"Enter a domain, like home.arpa."_s));
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        app.enter(domain, u"home.arpa"_s);
        app.push(u"Add domain"_s);
        QCOMPARE(app.window.activeFocusItem(), app.onPage(domain, 3));
        app.type(u"HOME.arpa."_s);
        QVERIFY(app.pageText().contains(u"This domain is already listed."_s));
        app.enter(domain, u"lan"_s, 3);
        QVERIFY(app.onPage(u"Save"_s)->isEnabled());
        app.enter(server, u"nas"_s);
        QVERIFY(app.pageText().contains(u"Enter a DNS server IP, like 192.168.1.1."_s));
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
    }

    void asksBeforeItOpensTheRules() {
        NetworkApp app(u"split-dns-both-ways"_s);
        openEditor(app);
        app.push(connection);
        app.choose(localDirectly);
        app.enter(server, u"172.16.0.1"_s);
        app.push(u"Edit local rules"_s);
        QTRY_VERIFY(app.dialogText().contains(u"Discard changes?"_s));
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.dialogText(), QString());
        QCOMPARE(app.valueOf(server), u"172.16.0.1"_s);
        app.push(u"Edit local rules"_s);
        app.answer(u"Discard"_s);
        QTRY_COMPARE(app.route(), Route::LocalNetworkSharing);
        QCOMPARE(app.policy().splitDns.resolver, u"10.8.0.1"_s);
    }

    void showsAConflictBeforeItReplacesNewerSettings() {
        NetworkApp app(u"split-dns"_s);
        openEditor(app);
        app.enter(u"Domain"_s, u"lan"_s);
        app.changePolicy(
            {{u"split_dns"_s, QJsonObject{{u"suffixes"_s, QJsonArray{u"corp.example"_s}}}}});
        app.push(u"Save"_s);
        QTRY_VERIFY(app.errorText().startsWith(u"This was also changed somewhere else."_s));
        QCOMPARE(app.valueOf(u"Domain"_s), u"lan"_s);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::SplitDns);
        QTRY_COMPARE(app.policy().splitDns.suffixes, QStringList{u"lan."_s});
    }

    void repairsLostSettingsTogetherWithARule() {
        NetworkApp app(u"split-dns-without-connection"_s);
        app.open(Route::SplitDns);
        QVERIFY(app.pageText().contains(u"need a connection"_s));
        app.push(u"Add local network rule"_s);
        app.waitFor(u"Next"_s);
        QCOMPARE(app.route(), Route::SplitDns);
        QCOMPARE(app.focusName(), u"Add rule"_s);
        app.enter(u"Local range"_s, u"192.168.1"_s);
        app.push(u"Next"_s);
        QVERIFY(app.errorText().contains(u"Check the name"_s));
        app.enter(u"Local range"_s, u"192.168.1.0/24"_s);
        app.push(u"Next"_s);
        QTRY_VERIFY(app.pageText().contains(u"Saving adds the local network rule"_s));
        QVERIFY(app.policy().rules.isEmpty());

        // Going back to the rule keeps what was typed here.
        app.enter(u"Domain"_s, u"lan"_s);
        app.enter(server, u"10.20.0.1"_s);
        app.push(u"Edit local rules"_s);
        app.waitFor(u"Next"_s);
        // Leaving would lose both steps, also when nothing has changed in this one.
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(app.dialogText().contains(u"Discard changes?"_s));
        app.answer(u"Keep editing"_s);
        QTRY_COMPARE(app.dialogText(), QString());
        app.enter(u"Local range"_s, u"10.20.0.0/24"_s);
        app.push(u"Next"_s);
        QTRY_COMPARE(app.valueOf(u"Domain"_s), u"lan"_s);
        QCOMPARE(app.valueOf(server), u"10.20.0.1"_s);
        app.push(u"Save"_s);
        app.waitFor(useSplitDns);
        QVERIFY(app.pageText().contains(localDirectly));
        QCOMPARE(app.policy().rules.size(), 1);
    }

    void backLeavesTheRepairAndNotThePage() {
        NetworkApp app(u"split-dns-without-connection"_s);
        app.open(Route::SplitDns);
        app.push(u"Add local network rule"_s);
        app.waitFor(u"Next"_s);
        app.press(Qt::Key_Escape);
        app.waitFor(u"Import WireGuard tunnel"_s);
        QCOMPARE(app.route(), Route::SplitDns);
        app.push(u"Add local network rule"_s);
        app.waitFor(u"Next"_s);
        app.enter(u"Name"_s, u"Home"_s);
        app.click(u"Back"_s);
        app.answer(u"Discard"_s);
        app.waitFor(u"Import WireGuard tunnel"_s);
        QCOMPARE(app.route(), Route::SplitDns);
        app.click(u"Back"_s);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void showsWhatIsChosenInALongMenu() {
        NetworkApp app(u"rules"_s);
        QJsonArray rules;
        for (int i = 0; i < 20; ++i)
            rules << QJsonObject{{u"id"_s, u"00000000-0000-4000-8000-0000000001%1"_s.arg(10 + i)},
                                 {u"name"_s, u"Home %1"_s.arg(i)},
                                 {u"enabled"_s, true},
                                 {u"cidrs"_s, QJsonArray{u"192.168.1.0/24"_s}}};
        app.changePolicy(
            {{u"rules"_s, rules},
             {u"split_dns"_s, QJsonObject{{u"enabled"_s, true},
                                          {u"suffixes"_s, QJsonArray{u"home.arpa"_s}},
                                          {u"home_resolver"_s, u"192.168.1.1"_s},
                                          {u"local_rule_id"_s, rules.last().toObject()[u"id"_s]},
                                          {u"path_mode"_s, u"SPLIT_DNS_PATH_MODE_LOCAL"_s}}}});
        app.resize(bothSizes.last());
        openEditor(app);
        app.push(localNetwork);
        QTRY_VERIFY(!app.options().isEmpty());
        // It scrolls once it has its size.
        const auto shown = [&app] {
            const QRectF room(QPointF(), app.window.size());
            for (const auto *option : app.options()) {
                if (option->property("isSelected").toBool())
                    return room.contains(option->mapRectToScene(option->boundingRect()));
            }
            return false;
        };
        QTRY_VERIFY(shown());
    }

    void fitsIntoTheSmallestWindow() {
        NetworkApp app(u"split-dns-both-ways"_s);
        app.resize(bothSizes.last());
        app.open(Route::SplitDns);
        QCOMPARE(app.stickingOut(), QStringList());
        app.open({edit});
        QCOMPARE(app.stickingOut(), QStringList());
        app.push(connection);
        QTRY_COMPARE(app.options().size(), 3);
        for (const auto *option : app.options())
            QVERIFY(QRectF(QPointF(), app.window.size())
                        .contains(option->mapRectToScene(option->boundingRect())));
    }
};

QTEST_MAIN(SplitDnsWindowTest)
#include "tst_split-dns-window.moc"
