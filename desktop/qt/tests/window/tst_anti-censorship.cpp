// SPDX-License-Identifier: GPL-3.0-or-later
// "Anti-censorship" and its ports. The cases of anti-censorship.spec.ts, wireguard-port.spec.ts and
// lwo-settings.spec.ts.
#include "page-steps.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

namespace {

const Obfuscation &stored(AppForTests &app) {
    return app.session.service.settings().obfuscation;
}

void openMethods(AppForTests &app) {
    openSettings(app);
    openRow(app, u"Mullvad settings"_s, Route::VpnSettings);
    openRow(app, u"Anti-censorship"_s, Route::AntiCensorship);
}

QQuickItem *customField(AppForTests &app) {
    return app.control(u"Custom"_s, QAccessible::EditableText);
}

bool isChosen(AppForTests &app, const QString &name) {
    return QAccessible::queryAccessibleInterface(app.control(name, QAccessible::ListItem))
        ->state()
        .selected;
}

} // namespace

class AntiCensorshipTest : public QObject {
    Q_OBJECT

private slots:
    void choosesEachMethod() {
        AppForTests app;
        openMethods(app);
        const auto places = placesOf(app, u"SplitOptionRow"_s);
        QCOMPARE(places.size(), 7);
        using enum ObfuscationMode;
        for (const auto &[name, mode] :
             {std::pair(u"WireGuard port"_s, WireGuardPort), std::pair(u"LWO"_s, Lwo),
              std::pair(u"QUIC"_s, Quic), std::pair(u"Shadowsocks"_s, Shadowsocks),
              std::pair(u"UDP-over-TCP"_s, Udp2Tcp), std::pair(u"None"_s, Off),
              std::pair(u"Automatic"_s, Auto)}) {
            pressRow(app, name);
            QTRY_COMPARE(stored(app).mode, mode);
            QTRY_VERIFY(isChosen(app, name));
            app.items(u"ScrollArea"_s).last()->setProperty("contentY", 0);
            QCOMPARE(placesOf(app, u"SplitOptionRow"_s), places);
        }
        QCOMPARE(app.description(u"LWO"_s),
                 u"Port: Automatic, Use the right arrow key to focus the settings button."_s);
    }

    void explainsThePurposeBeforeTheCost() {
        AppForTests app;
        app.resize(QSize(640, 480));
        openMethods(app);
        const auto purpose = u"These methods may be useful in situations where you are blocked "
                             "from reaching Mullvad. When \"Automatic\" is selected, the app will "
                             "attempt all methods until one works."_s;
        const auto cost = u"Please note that these methods do not improve performance, and may "
                          "increase system utilization and battery consumption."_s;
        auto *lead = app.control(purpose, QAccessible::StaticText);
        auto *note = app.control(cost, QAccessible::StaticText);
        QVERIFY(lead->mapToScene(QPointF(0, lead->height())).y() <= note->mapToScene({}).y());
        QVERIFY(lead->mapToScene({}).x() < note->mapToScene({}).x());
        app.press(Qt::Key_Tab);
        QVERIFY(app.control(u"Automatic"_s, QAccessible::ListItem)->hasActiveFocus());
        const auto places = placesOf(app, u"SplitOptionRow"_s);
        const auto call = u"SetObfuscationSettings"_s;
        app.press(Qt::Key_Down);
        app.service.failNext(call, u"INTERNAL"_s);
        app.press(Qt::Key_Return);
        waitForCall(app.service, call);
        app.service.holdNext(call);
        app.press(Qt::Key_Return);
        waitForCall(app.service, call);
        QVERIFY(isChosen(app, u"Automatic"_s));
        QCOMPARE(placesOf(app, u"SplitOptionRow"_s), places);
        app.service.release(call);
        QTRY_VERIFY(isChosen(app, u"WireGuard port"_s));
        QCOMPARE(placesOf(app, u"SplitOptionRow"_s), places);
    }

    void goesThroughTheMethodsWithTheKeyboard() {
        AppForTests app;
        openMethods(app);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Automatic"_s);
        // Only a method with a page has a second button.
        app.press(Qt::Key_Right);
        QCOMPARE(app.focusName(), u"Automatic"_s);
        app.press(Qt::Key_Down);
        app.press(Qt::Key_Down);
        QCOMPARE(app.focusName(), u"LWO"_s);
        app.press(Qt::Key_Right);
        QCOMPARE(app.focusName(), u"LWO settings"_s);
        app.press(Qt::Key_Left);
        QCOMPARE(app.focusName(), u"LWO"_s);
        app.press(Qt::Key_Right);
        app.press(Qt::Key_Return);
        waitForPage(app, Route::Lwo);
        QCOMPARE(stored(app).mode, ObfuscationMode::Auto);
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::AntiCensorship);
        app.press(Qt::Key_Tab);
        app.press(Qt::Key_End);
        QCOMPARE(app.focusName(), u"None"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(stored(app).mode, ObfuscationMode::Off);
    }

    void choosesPorts_data() {
        QTest::addColumn<QString>("button");
        QTest::addColumn<Route>("route");
        QTest::newRow("WireGuard") << u"WireGuard port settings"_s << Route::WireguardPort;
        QTest::newRow("LWO") << u"LWO settings"_s << Route::Lwo;
    }

    void choosesPorts() {
        QFETCH(QString, button);
        QFETCH(Route, route);
        AppForTests app;
        openMethods(app);
        openRow(app, button, route);
        const auto port = [&] {
            return route == Route::Lwo ? stored(app).lwoPort : stored(app).wireGuardPort;
        };
        const auto text = [&] { return customField(app)->property("text").toString(); };
        const auto places = placesOf(app, u"OptionRow"_s) + placesOf(app, u"InputOptionRow"_s);
        QCOMPARE(places.size(), 4);
        QVERIFY(isChosen(app, u"Automatic"_s));
        app.click(u"51820"_s);
        QTRY_COMPARE(port(), 51820u);
        app.click(u"53"_s);
        QTRY_COMPARE(port(), 53u);
        QTRY_VERIFY(isChosen(app, u"53"_s));

        // The row leads to its field. Without a number it chooses nothing.
        app.click(u"Custom"_s, QAccessible::ListItem);
        QCOMPARE(app.focusName(), u"Custom"_s);
        QCOMPARE(port(), 53u);
        app.type(u"a40 01"_s);
        QCOMPARE(text(), u"4001"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(port(), 4001u);
        QTRY_VERIFY(isChosen(app, u"Custom"_s));

        // A wrong one is marked, not saved, and goes back when the user goes elsewhere.
        app.click(customField(app));
        app.press(Qt::Key_End);
        app.press(Qt::Key_Backspace);
        QVERIFY(customField(app)->property("invalid").toBool());
        app.press(Qt::Key_Return);
        app.click(app.items(u"InfoButton"_s).first());
        app.waitFor(u"Got it!"_s);
        QVERIFY(app.has(u"The custom port can be any value inside the valid ranges: 53, "
                        "4000-33433, 51820."_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Got it!"_s));
        QCOMPARE(text(), u"4001"_s);
        QCOMPARE(port(), 4001u);

        app.click(u"Automatic"_s);
        QTRY_COMPARE(port(), 0u);
        QTRY_VERIFY(!isChosen(app, u"Custom"_s));
        QCOMPARE(placesOf(app, u"OptionRow"_s) + placesOf(app, u"InputOptionRow"_s), places);
        goBack(app, Route::AntiCensorship);
        // The other ports and the method are as they were.
        QCOMPARE(stored(app), Obfuscation());
    }

    void showsNoFocusToWhoUsesTheMouse_data() { choosesPorts_data(); }

    // As in the old app: not when the page opens, not at what was clicked, and no longer at the field after Enter.
    void showsNoFocusToWhoUsesTheMouse() {
        QFETCH(QString, button);
        QFETCH(Route, route);
        AppForTests app;
        openMethods(app);
        const auto seen = [&app] {
            QStringList kinds(app.items(u"FocusRing"_s).size(), u"ring"_s);
            for (const auto *box : app.items(u"FieldBox"_s)) {
                if (box->property("focused").toBool())
                    kinds << u"field"_s;
            }
            return kinds;
        };
        app.click(button);
        waitForPage(app, route);
        QCOMPARE(app.focusName(), app.items(u"Page"_s).first()->property("title").toString());
        QCOMPARE(seen(), QStringList());
        app.click(u"51820"_s);
        QTRY_VERIFY(isChosen(app, u"51820"_s));
        QCOMPARE(seen(), QStringList());
        app.fill(u"Custom"_s, u"5000"_s);
        QCOMPARE(seen(), QStringList{u"field"_s});
        app.press(Qt::Key_Return);
        QTRY_VERIFY(isChosen(app, u"Custom"_s));
        QCOMPARE(seen(), QStringList());
        // But the keyboard shows where it is.
        app.press(Qt::Key_Up);
        QCOMPARE(app.focusName(), u"53"_s);
        QCOMPARE(seen(), QStringList{u"ring"_s});
    }

    void choosesAPortOnlyWithTheRow_data() { choosesPorts_data(); }

    void choosesAPortOnlyWithTheRow() {
        QFETCH(QString, button);
        QFETCH(Route, route);
        AppForTests app;
        openMethods(app);
        openRow(app, button, route);
        const auto port = [&] {
            return route == Route::Lwo ? stored(app).lwoPort : stored(app).wireGuardPort;
        };
        const auto elsewhere = [&] {
            app.items(u"InfoButton"_s).first()->forceActiveFocus(Qt::TabFocusReason);
        };
        const auto fill = [&](const QString &text) {
            customField(app)->forceActiveFocus(Qt::TabFocusReason);
            for (int i = 0; i < 5; ++i)
                app.press(Qt::Key_Backspace);
            app.type(text);
        };
        const auto text = [&] { return customField(app)->property("text").toString(); };
        const auto isInvalid = [&] { return customField(app)->property("invalid").toBool(); };

        fill(u"4001"_s);
        app.click(customField(app));
        QVERIFY(isChosen(app, u"Automatic"_s));
        // The last valid number comes back, also after one that is too small and after none.
        elsewhere();
        QCOMPARE(text(), u"4001"_s);
        for (const auto &wrong : {u"123"_s, u""_s}) {
            fill(wrong);
            QVERIFY(isInvalid());
            elsewhere();
            QCOMPARE(text(), u"4001"_s);
            QVERIFY(!isInvalid());
        }
        QVERIFY(!app.service.takeCalls().contains(u"SetObfuscationSettings"_s));

        auto *row = app.control(u"Custom"_s, QAccessible::ListItem);
        QTest::mouseClick(&app.window, Qt::LeftButton, {},
                          row->mapToScene(QPointF(60, row->height() / 2)).toPoint());
        QTRY_COMPARE(port(), 4001u);
        QTRY_VERIFY(isChosen(app, u"Custom"_s));
    }

    void checksAgainWhenTheRangesChange() {
        AppForTests app;
        openMethods(app);
        openRow(app, u"WireGuard port settings"_s, Route::WireguardPort);
        app.click(u"Custom"_s, QAccessible::ListItem);
        app.type(u"4001"_s);
        QVERIFY(!customField(app)->property("invalid").toBool());
        const QJsonObject range{{u"first"_s, 51820}, {u"last"_s, 51820}};
        const QJsonObject ports{{u"port_ranges"_s, QJsonArray{range}}};
        const QJsonObject list{{u"endpoint_data"_s, ports}};
        app.service.control(u"event"_s, {{u"value"_s, QJsonObject{{u"relay_list"_s, list}}}});
        QTRY_VERIFY(customField(app)->property("invalid").toBool());
    }

    void takesAnyPortForShadowsocks() {
        AppForTests app;
        openMethods(app);
        openRow(app, u"Shadowsocks settings"_s, Route::Shadowsocks);
        QVERIFY(app.items(u"InfoButton"_s).isEmpty());
        customField(app)->forceActiveFocus(Qt::TabFocusReason);
        app.type(u"99999"_s);
        app.press(Qt::Key_Return);
        QVERIFY(customField(app)->property("invalid").toBool());
        app.press(Qt::Key_Backspace);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(stored(app).shadowsocksPort, 9999u);
        goBack(app, Route::AntiCensorship);
        QVERIFY(app.description(u"Shadowsocks"_s).startsWith(u"Port: 9999"_s));
    }

    void choosesAPortForUdpOverTcp() {
        AppForTests app;
        openMethods(app);
        openRow(app, u"UDP-over-TCP settings"_s, Route::UdpOverTcp);
        QVERIFY(!app.has(u"Custom"_s));
        for (const auto &[name, port] :
             {std::pair(u"80"_s, 80u), std::pair(u"443"_s, 443u), std::pair(u"5001"_s, 5001u),
              std::pair(u"Automatic"_s, 0u)}) {
            app.click(name);
            QTRY_COMPARE(stored(app).udp2tcpPort, port);
        }
    }
};

QTEST_MAIN(AntiCensorshipTest)
#include "tst_anti-censorship.moc"
