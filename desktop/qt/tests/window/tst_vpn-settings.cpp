// SPDX-License-Identifier: GPL-3.0-or-later
// "Mullvad settings", DAITA and multihop. The cases of inherited-screens.spec.ts and feature-indicators.spec.ts
// that are about them.
#include "installed-app.h"
#include "page-steps.h"

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

namespace {

const auto customDns = u"Use custom DNS server"_s;
const auto blockers = u"DNS content blockers"_s;

void openVpnSettings(AppForTests &app) {
    openSettings(app);
    openRow(app, u"Mullvad settings"_s, Route::VpnSettings);
}

const TunnelOptions &options(AppForTests &app) {
    return app.session.service.settings().tunnelOptions;
}

QRectF placeOf(AppForTests &app, const QString &name) {
    const auto *item = app.control(name);
    return item->mapRectToScene(item->boundingRect());
}

} // namespace

class VpnSettingsTest : public QObject {
    Q_OBJECT

private slots:
    void pointsOutTheWarningInEveryLanguage_data() {
        QTest::addColumn<QString>("language");
        QTest::addColumn<int>("paragraphs");
        QTest::newRow("English") << QString() << 3;
        // Nothing marks the end of a sentence there, so the paragraph stays in one piece.
        QTest::newRow("Thai") << u"th"_s << 2;
    }
    void pointsOutTheWarningInEveryLanguage() {
        QFETCH(const QString, language);
        QFETCH(const int, paragraphs);
        AppForTests app({.language = language});
        app.session.navigation.push(Route::VpnSettings);
        QTRY_VERIFY(app.route() == Route::VpnSettings && app.items(u"Page"_s).size() == 1);
        QList<QQuickItem *> shields;
        for (auto *button : app.items(u"InfoButton"_s)) {
            if (button->property("subject").toString() == u"shield"_s)
                shields << button;
        }
        QCOMPARE(shields.size(), 1);
        QVERIFY(QMetaObject::invokeMethod(shields.first(), "clicked"));
        const auto *page = app.items(u"Page"_s).first();
        QList<QQuickItem *> texts;
        const auto readDialog = [&] {
            texts = app.items(u"MarkedText"_s);
            texts.removeIf([page](const auto *text) { return page->isAncestorOf(text); });
            return texts.size();
        };
        QTRY_COMPARE(readDialog(), paragraphs);
        const auto isStrong = [](const QQuickItem *text) {
            return text->property("font").value<QFont>().weight() > QFont::Normal;
        };
        QVERIFY(isStrong(texts.last()));
        if (paragraphs > 2)
            QVERIFY(!isStrong(texts[1]));
    }

    void switchesEachSetting() {
        const InstalledApp installed;
        AppForTests app;
        openVpnSettings(app);
        pressRow(app, u"Launch app on start-up"_s);
        QTRY_VERIFY(app.isChecked(u"Launch app on start-up"_s));
        QVERIFY(installed.startsWithTheSystem());
        for (const auto &name : {u"In-tunnel IPv6"_s, u"Quantum-resistant tunnel"_s}) {
            const bool before = app.isChecked(name);
            pressRow(app, name);
            QTRY_COMPARE(app.isChecked(name), !before);
        }
        // It only tells that it is on.
        QVERIFY(app.isChecked(u"Kill switch"_s));
        QVERIFY(!app.control(u"Kill switch"_s, QAccessible::CheckBox)->isEnabled());
        QCOMPARE(app.description(u"Anti-censorship"_s), u"Automatic"_s);
        pressRow(app, u"IPv6"_s);
        QTRY_COMPARE(std::get<RelayChoice>(app.session.service.settings().relay).ipVersion,
                     relays::IpVersion::V6);
        openRow(app, u"Anti-censorship"_s, Route::AntiCensorship);
        goBack(app, Route::VpnSettings);
        openRow(app, u"Server IP override"_s, Route::SettingsImport);
    }

    void staysOffWhenTheAppCannotStartWithTheSystem() {
        // Krtek may be installed on this computer.
        const QTemporaryDir nothingInstalled;
        const QByteArray before = qgetenv("XDG_DATA_DIRS");
        const auto putBack = qScopeGuard([&before] { qputenv("XDG_DATA_DIRS", before); });
        qputenv("XDG_DATA_DIRS", QFile::encodeName(nothingInstalled.path()));
        AppForTests app;
        openVpnSettings(app);
        pressRow(app, u"Launch app on start-up"_s);
        QTest::qWait(50);
        QVERIFY(!app.isChecked(u"Launch app on start-up"_s));
    }

    void blocksOrUsesOtherServers() {
        AppForTests app;
        openVpnSettings(app);
        const auto place = placeOf(app, customDns);
        QVERIFY(!app.has(u"Ads"_s));
        app.click(blockers, QAccessible::Button);
        app.waitFor(u"Ads"_s);
        for (const auto &name : {u"Ads"_s, u"Trackers"_s, u"Malware"_s, u"Gambling"_s,
                                 u"Adult content"_s, u"Social media"_s}) {
            pressRow(app, name);
            QTRY_VERIFY(app.isChecked(name));
        }
        QVERIFY(options(app).dns.blockSocialMedia);
        QVERIFY(!app.isEnabled(customDns));
        QCOMPARE(app.description(customDns),
                 u"Disable all DNS content blockers above to activate this setting."_s);
        // Open again when the user comes back.
        openRow(app, u"Anti-censorship"_s, Route::AntiCensorship);
        goBack(app, Route::VpnSettings);
        QVERIFY(app.has(u"Ads"_s));

        app.showScene(u"custom-dns"_s);
        app.items(u"ScrollArea"_s).last()->setProperty("contentY", 0);
        QTRY_COMPARE(placeOf(app, customDns), place);
        QVERIFY(!app.isEnabled(blockers));
        QVERIFY(app.isEnabled(customDns) && app.isChecked(customDns));
        QVERIFY(!app.has(u"Ads"_s));
        // What explains them can still be read.
        app.click(app.items(u"InfoButton"_s).first());
        app.waitFor(u"This might cause issues on certain websites, services, and apps."_s);
        QVERIFY(app.has(u"Attention: this setting cannot be used in combination with Use custom "
                        "DNS server"_s));
    }

    void takesDnsServers() {
        AppForTests app;
        openVpnSettings(app);
        app.click(customDns);
        app.waitFor(u"Enter IP"_s);
        QCOMPARE(app.focusName(), u"Enter IP"_s);
        QVERIFY(app.isChecked(customDns));
        app.type(u"nonsense"_s);
        app.press(Qt::Key_Return);
        QTRY_VERIFY(app.control(u"Enter IP"_s)->property("color").value<QColor>() ==
                    QColor(u"#f2a79a"_s));
        QCOMPARE(app.focusName(), u"Enter IP"_s);
        QVERIFY(!app.service.takeCalls().contains(u"SetDnsOptions"_s));
        // Escape closes the field and not the page. Without a server the switch is off again.
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.isChecked(customDns));
        QCOMPARE(app.route(), Route::VpnSettings);
        QTRY_COMPARE(app.focusName(), customDns);

        app.press(Qt::Key_Space);
        QTRY_COMPARE(app.focusName(), u"Enter IP"_s);
        app.type(u"9.9.9.9"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(options(app).dns.addresses, QStringList{u"9.9.9.9"_s});
        QCOMPARE(options(app).dns.state, DnsState::Custom);
        QTRY_COMPARE(app.focusName(), u"Add a server"_s);

        app.press(Qt::Key_Space);
        QTRY_COMPARE(app.focusName(), u"Enter IP"_s);
        app.type(u"192.168.1.1"_s);
        app.press(Qt::Key_Return);
        app.waitFor(u"Add anyway"_s);
        QTRY_COMPARE(app.focusName(), u"Back"_s);
        QVERIFY(app.window.activeFocusItem()->property("visualFocus").toBool());
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.focusName(), u"Enter IP"_s);
        QCOMPARE(options(app).dns.addresses.size(), 1);
        app.press(Qt::Key_Return);
        app.waitFor(u"Add anyway"_s);
        app.click(u"Add anyway"_s);
        QTRY_COMPARE(options(app).dns.addresses, (QStringList{u"9.9.9.9"_s, u"192.168.1.1"_s}));
        QTRY_COMPARE(app.focusName(), u"Add a server"_s);
    }

    void leavesTheFocusWhereTheUserGoes() {
        AppForTests app;
        openVpnSettings(app);
        app.click(customDns);
        app.waitFor(u"Enter IP"_s);
        app.type(u"nonsense"_s);
        app.press(Qt::Key_Return);
        app.control(u"In-tunnel IPv6"_s)->forceActiveFocus(Qt::TabFocusReason);
        QTRY_VERIFY(!app.has(u"Enter IP"_s));
        QTest::qWait(0);
        QCOMPARE(app.focusName(), u"In-tunnel IPv6"_s);
    }

    void changesAndRemovesDnsServers() {
        AppForTests app(u"custom-dns"_s);
        openVpnSettings(app);
        app.click(u"192.0.2.53"_s);
        QTRY_COMPARE(app.focusName(), u"Enter IP"_s);
        app.press(Qt::Key_Backspace);
        app.type(u"4"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(options(app).dns.addresses, (QStringList{u"192.0.2.54"_s, u"9.9.9.9"_s}));
        QTRY_COMPARE(app.focusName(), u"192.0.2.54"_s);
        // Going elsewhere closes the field without saving.
        app.press(Qt::Key_Space);
        QTRY_COMPARE(app.focusName(), u"Enter IP"_s);
        app.type(u"9"_s);
        app.click(u"9.9.9.9"_s);
        QTRY_VERIFY(app.has(u"192.0.2.54"_s));
        QCOMPARE(app.focusName(), u"Enter IP"_s);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.focusName(), u"9.9.9.9"_s);

        // The switch closes the field for a new one.
        app.click(u"Add a server"_s);
        QTRY_COMPARE(app.focusName(), u"Enter IP"_s);
        app.click(customDns);
        QTRY_COMPARE(options(app).dns.state, DnsState::Default);
        QTRY_VERIFY(!app.has(u"Add a server"_s));
        QCOMPARE(options(app).dns.addresses.size(), 2);
        app.click(customDns);
        app.waitFor(u"Add a server"_s);

        for (int left = 1; left >= 0; --left) {
            app.click(app.items(u"EntryRow"_s).first()->findChildren<QQuickItem *>().constFirst());
            app.press(Qt::Key_Escape);
            app.click(u"Remove item"_s);
            QTRY_COMPARE(options(app).dns.addresses.size(), left);
        }
        QTRY_VERIFY(!app.isChecked(customDns));
        QTRY_COMPARE(app.focusName(), customDns);
    }

    void savesTheMtu() {
        AppForTests app;
        openVpnSettings(app);
        auto *field = app.control(u"MTU"_s, QAccessible::EditableText);
        const auto text = [field] { return field->property("text").toString(); };
        field->forceActiveFocus(Qt::TabFocusReason);
        app.type(u"13a00"_s);
        QCOMPARE(text(), u"1300"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(options(app).mtu, 1300u);
        // Enter ends the typing, and Tab goes on from there.
        QVERIFY(!field->hasActiveFocus());
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Server IP override"_s);
        app.press(Qt::Key_Backtab);
        QVERIFY(field->hasActiveFocus());
        // A wrong one stays to be corrected, and goes back when the user goes elsewhere.
        app.press(Qt::Key_Backspace);
        app.press(Qt::Key_Return);
        QVERIFY(field->hasActiveFocus());
        QVERIFY(field->property("invalid").toBool());
        app.press(Qt::Key_Tab);
        QTRY_COMPARE(text(), u"1300"_s);
        QCOMPARE(app.focusName(), u"Server IP override"_s);
        app.press(Qt::Key_Backtab);
        field->setProperty("text", QString());
        app.type(u"1420"_s);
        app.press(Qt::Key_Tab);
        QTRY_COMPARE(options(app).mtu, 1420u);
        app.press(Qt::Key_Backtab);
        for (int i = 0; i < 4; ++i)
            app.press(Qt::Key_Backspace);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(options(app).mtu, 0u);
        QCOMPARE(app.service.takeCalls().count(u"SetWireguardMtu"_s), 3);

        // What was refused can be sent again.
        app.service.failNext(u"SetWireguardMtu"_s, u"INTERNAL"_s);
        app.click(field);
        app.type(u"1300"_s);
        app.press(Qt::Key_Return);
        waitForCall(app.service, u"SetWireguardMtu"_s);
        QTRY_COMPARE(app.items(u"NumberRow"_s).first()->property("sent").toString(), QString());
        app.click(field);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(options(app).mtu, 1300u);
    }

    void savesTheLastMtuAfterAnOlderOneHasFailed() {
        AppForTests app;
        openVpnSettings(app);
        auto *field = app.control(u"MTU"_s, QAccessible::EditableText);
        const auto choose = [&](const QString &mtu) {
            field->forceActiveFocus(Qt::TabFocusReason);
            while (!field->property("text").toString().isEmpty())
                app.press(Qt::Key_Backspace);
            app.type(mtu);
            app.press(Qt::Key_Return);
        };
        // Both wait for another change. The first one fails then, and the second one takes some time.
        app.service.holdNext(u"SetEnableIpv6"_s);
        app.session.mullvadSettings.setEnableIpv6(true);
        waitForCall(app.service, u"SetEnableIpv6"_s);
        app.service.failNext(u"SetWireguardMtu"_s, u"INTERNAL"_s);
        app.service.holdNext(u"SetWireguardMtu"_s);
        choose(u"1300"_s);
        choose(u"1420"_s);
        app.service.release(u"SetEnableIpv6"_s);
        int sent = 0;
        QVERIFY(QTest::qWaitFor([&] {
            sent += int(app.service.takeCalls().count(u"SetWireguardMtu"_s));
            return sent == 2;
        }));
        choose({});
        app.service.release(u"SetWireguardMtu"_s);
        waitForCall(app.service, u"SetWireguardMtu"_s);
        QTRY_COMPARE(options(app).mtu, 0u);
    }

    void readsDaitaWithoutLosingTheSwitch() {
        AppForTests app;
        app.resize(QSize(640, 480));
        openSettings(app);
        openRow(app, u"DAITA"_s, Route::DaitaSettings);
        const auto enable = u"Enable"_s;
        const auto next = u"Next slide"_s;
        const auto picture = u"Illustration showing VPN traffic without DAITA"_s;
        const auto lead = u"DAITA (Defence against AI-guided Traffic Analysis) hides patterns in "
                          "your encrypted VPN traffic."_s;
        QVERIFY(app.has(enable, QAccessible::CheckBox));
        QVERIFY(app.has(lead, QAccessible::StaticText));
        const auto place = placeOf(app, enable);
        QVERIFY(app.window.contentItem()->boundingRect().contains(place));
        QVERIFY(placeOf(app, lead).bottom() <= placeOf(app, picture).top());
        const auto arrow = placeOf(app, next);
        app.control(next, QAccessible::Button)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Right);
        QVERIFY(app.has(u"Illustration showing VPN traffic with DAITA enabled"_s,
                        QAccessible::Graphic));
        QCOMPARE(placeOf(app, next), arrow);
        QCOMPARE(placeOf(app, enable), place);
        app.control(u"Previous slide"_s, QAccessible::Button)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Left);
        QVERIFY(app.has(picture, QAccessible::Graphic));
        QCOMPARE(placeOf(app, enable), place);

        const auto call = u"SetEnableDaita"_s;
        app.service.failNext(call, u"INTERNAL"_s);
        pressRow(app, enable);
        waitForCall(app.service, call);
        app.service.holdNext(call);
        pressRow(app, enable);
        waitForCall(app.service, call);
        QVERIFY(!app.isChecked(enable));
        QCOMPARE(placeOf(app, enable), place);
        app.service.release(call);
        QTRY_VERIFY(app.isChecked(enable));
        QCOMPARE(placeOf(app, enable), place);

        // The longer German explanation can scroll. Tab still brings the switch into view.
        app.control(next, QAccessible::Button)->forceActiveFocus(Qt::TabFocusReason);
        app.preferences.change([](auto &values) { values.preferredLocale = u"de"_s; });
        const auto translated = app.catalog.text(translatable("", "Enable"));
        QVERIFY(translated != enable);
        app.waitFor(translated);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), translated);
        QTRY_VERIFY(placeOf(app, translated).bottom() <= app.window.height());
    }

    void switchesDaita() {
        AppForTests app;
        openSettings(app);
        openRow(app, u"DAITA"_s, Route::DaitaSettings);
        QVERIFY(app.has(u"Illustration showing VPN traffic without DAITA"_s, QAccessible::Graphic));
        const auto place = placeOf(app, u"Enable"_s);
        app.control(u"Next slide"_s)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Right);
        app.waitFor(u"Illustration showing VPN traffic with DAITA enabled"_s);
        QCOMPARE(placeOf(app, u"Enable"_s), place);
        pressRow(app, u"Enable"_s);
        QTRY_VERIFY(app.isChecked(u"Enable"_s));
        QVERIFY(options(app).daita);
    }

    void choosesWhenToUseTwoServers() {
        AppForTests app(u"multihop"_s);
        const auto before = std::get<RelayChoice>(app.session.service.settings().relay);
        openSettings(app);
        openRow(app, u"Multihop"_s, Route::MultihopSettings);
        auto expected = before;
        for (const auto &[name, mode] : {std::pair(u"Never"_s, Multihop::Never),
                                         std::pair(u"When needed"_s, Multihop::WhenNeeded),
                                         std::pair(u"Always"_s, Multihop::Always)}) {
            pressRow(app, name);
            expected.multihop = mode;
            QTRY_COMPARE(app.session.service.settings().relay, RelaySettings(expected));
        }
    }

    void replacesAServerOfTheUsersOwn() {
        AppForTests app;
        openSettings(app);
        openRow(app, u"Multihop"_s, Route::MultihopSettings);
        app.showScene(u"custom-relay"_s);
        // The first change here takes the place of a server of the user's own.
        QTRY_VERIFY(std::holds_alternative<CustomRelay>(app.session.service.settings().relay));
        QVERIFY(app.isEnabled(u"Always"_s));
        pressRow(app, u"Always"_s);
        QTRY_COMPARE(app.session.service.settings().relay,
                     RelaySettings(RelayChoice{.multihop = Multihop::Always}));
    }

    void opensTheRowOfEachFeature() {
        AppForTests app(u"connected-with-all-features"_s);
        const QList<std::tuple<QString, Route, QString>> places{
            {u"DAITA"_s, Route::DaitaSettings, u"Enable"_s},
            {u"Multihop"_s, Route::MultihopSettings, u"When needed"_s},
            {u"Quantum resistance"_s, Route::VpnSettings, u"Quantum-resistant tunnel"_s},
            {u"Custom DNS"_s, Route::VpnSettings, customDns},
            {u"MTU"_s, Route::VpnSettings, u"MTU"_s},
            {u"DNS content blockers"_s, Route::VpnSettings, blockers},
            {u"QUIC"_s, Route::AntiCensorship, u"Automatic"_s}};
        app.click(u"Active features"_s);
        waitForPage(app, Route::ActiveFeatures);
        for (const auto &[feature, route, row] : places) {
            if (!app.has(feature))
                continue;
            openRow(app, feature, route);
            QTRY_COMPARE(app.focusName(), row);
            // All of it is in view.
            const auto *area = app.items(u"ScrollArea"_s).last();
            const auto view = area->mapRectToScene(area->boundingRect());
            QVERIFY2(view.contains(placeOf(app, row)), qPrintable(feature));
            goBack(app, Route::ActiveFeatures);
        }
        // It is at the top, and the other rows get darker for a moment, but not the options under a title.
        openRow(app, u"Custom DNS"_s, Route::VpnSettings);
        const auto *area = app.items(u"ScrollArea"_s).last();
        const auto *shade = area->findChild<QQuickItem *>(u"shade"_s);
        QTRY_VERIFY(shade && shade->isVisible());
        const qreal top = placeOf(app, customDns).top() - area->mapToScene(QPointF()).y();
        QVERIFY2(top >= 0 && top < 20, qPrintable(QString::number(top)));
        QStringList dark;
        for (const auto &name :
             {customDns, u"In-tunnel IPv6"_s, u"Quantum-resistant tunnel"_s, u"IPv4"_s, u"MTU"_s}) {
            const auto parts = shade->childItems();
            if (std::ranges::any_of(parts, [&](const auto *part) {
                    return part->mapRectToScene(part->boundingRect())
                        .contains(placeOf(app, name).center());
                }))
                dark << name;
        }
        QCOMPARE(dark, (QStringList{u"In-tunnel IPv6"_s, u"Quantum-resistant tunnel"_s, u"MTU"_s}));
        QTRY_VERIFY(!shade->isVisible());
        goBack(app, Route::ActiveFeatures);

        // Only once: on the way back the page is as the user has left it.
        openRow(app, blockers, Route::VpnSettings);
        QVERIFY(app.has(u"Ads"_s));
        openRow(app, u"Anti-censorship"_s, Route::AntiCensorship);
        goBack(app, Route::VpnSettings);
        QCOMPARE(app.focusName(), u"Mullvad settings"_s);
    }
};

QTEST_MAIN(VpnSettingsTest)
#include "tst_vpn-settings.moc"
