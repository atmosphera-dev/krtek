// SPDX-License-Identifier: GPL-3.0-or-later
// "API access" and the page to add or change a method, with the cases of inherited-screens.spec.ts about it.
#include "page-steps.h"

#include <QJsonArray>
#include <QJsonObject>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

namespace {

const auto bridges = u"Mullvad Bridges"_s;
const auto working = u"working_proxies"_s;
const auto nameTaken = u"Please select a name for the access method not already in use."_s;

void openApiAccess(AppForTests &app) {
    openSettings(app);
    openRow(app, u"API access"_s, Route::ApiAccessMethods);
}

const AccessMethods &methods(AppForTests &app) {
    return app.session.service.settings().accessMethods;
}

// The button of a method, by what is said about it.
QQuickItem *more(AppForTests &app, const QString &method) {
    for (auto *button : app.items(u"IconButton"_s)) {
        if (button->property("text").toString() == u"More actions" &&
            button->property("description").toString() == method)
            return button;
    }
    qFatal("%ls has no menu", qUtf16Printable(method));
}

void choose(AppForTests &app, const QString &method, const QString &action) {
    app.click(more(app, method));
    app.waitFor(action);
    app.click(action, QAccessible::MenuItem);
}

QString statusOf(AppForTests &app, const QString &method) {
    return QAccessible::queryAccessibleInterface(app.control(method, QAccessible::ListItem))
        ->text(QAccessible::Description);
}

void setReachable(AppForTests &app, bool isReachable) {
    app.service.control(u"set"_s, {{u"name"_s, working}, {u"value"_s, isReachable}});
}

void openNewMethod(AppForTests &app) {
    openApiAccess(app);
    app.click(u"Add"_s);
    waitForPage(app, Route::EditApiAccessMethods);
}

void replace(AppForTests &app, const QString &field, const QString &text) {
    app.control(field, QAccessible::EditableText)->forceActiveFocus(Qt::TabFocusReason);
    app.press(Qt::Key_A, Qt::ControlModifier);
    app.press(Qt::Key_Backspace);
    app.type(text);
}

void fillShadowsocks(AppForTests &app, const QString &name = u"Mine"_s) {
    replace(app, u"Name"_s, name);
    replace(app, u"Server"_s, u"192.0.2.82"_s);
    replace(app, u"Port"_s, u"8388"_s);
}

void setType(AppForTests &app, Qt::Key key) {
    app.control(u"Type"_s)->forceActiveFocus(Qt::TabFocusReason);
    app.press(key);
}

QString valueOf(AppForTests &app, const QString &field) {
    return app.control(field, QAccessible::EditableText)->property("text").toString();
}

QString errorText(AppForTests &app) {
    auto *footer = app.items(u"EditorFooter"_s).last();
    return footer->property("errorText").toString();
}

} // namespace

class ApiAccessTest : public QObject {
    Q_OBJECT

private slots:
    void switchesAMethod() {
        AppForTests app;
        openApiAccess(app);
        QCOMPARE(statusOf(app, u"Direct"_s), u"In use"_s);
        QVERIFY(app.isChecked(bridges));
        app.click(bridges, QAccessible::CheckBox);
        QTRY_VERIFY(!app.isChecked(bridges));
        QVERIFY(!methods(app).bridges.enabled);
        // Only the switch does that.
        auto *row = app.control(bridges, QAccessible::ListItem);
        QTest::mouseClick(&app.window, Qt::LeftButton, {},
                          row->mapToScene(QPointF(30, 20)).toPoint());
        app.press(Qt::Key_Tab);
        QVERIFY(!app.service.takeCalls().contains(u"SetApiAccessMethod"_s));
        QVERIFY(!app.isChecked(bridges));
        // The service refuses: it stays as it is.
        app.service.failNext(u"UpdateApiAccessMethod"_s, u"INTERNAL"_s);
        app.click(bridges, QAccessible::CheckBox);
        app.waitForRequest(u"UpdateApiAccessMethod"_s);
        app.click(u"Encrypted DNS proxy"_s, QAccessible::CheckBox);
        QTRY_VERIFY(!app.isChecked(u"Encrypted DNS proxy"_s));
        QVERIFY(!app.isChecked(bridges));
    }

    void testsAndUsesAMethod() {
        AppForTests app;
        openApiAccess(app);
        app.click(more(app, u"Direct"_s));
        app.waitFor(u"Use"_s);
        QVERIFY(!app.isEnabled(u"Use"_s));
        QVERIFY(!app.has(u"Delete"_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Use"_s));
        const auto places = placesOf(app, u"AccessMethodRow"_s);

        app.service.holdNext(u"TestApiAccessMethodById"_s);
        choose(app, bridges, u"Test"_s);
        QTRY_COMPARE(statusOf(app, bridges), u"Testing..."_s);
        QCOMPARE(placesOf(app, u"AccessMethodRow"_s), places);
        app.release(u"TestApiAccessMethodById"_s);
        QTRY_COMPARE(statusOf(app, bridges), u"API reachable"_s);
        QCOMPARE(placesOf(app, u"AccessMethodRow"_s), places);
        QCOMPARE(app.session.service.currentAccessMethod().name, u"Direct"_s);

        // One that can't be reached is not used.
        setReachable(app, false);
        choose(app, bridges, u"Use"_s);
        QTRY_COMPARE(statusOf(app, bridges), u"API unreachable"_s);
        QCOMPARE(statusOf(app, u"Direct"_s), u"In use"_s);
        QVERIFY(!app.service.takeCalls().contains(u"SetApiAccessMethod"_s));
        setReachable(app, true);
        choose(app, bridges, u"Use"_s);
        QTRY_COMPARE(app.session.service.currentAccessMethod().name, bridges);
        QTRY_COMPARE(statusOf(app, u"Direct"_s), QString());
    }

    void theResultGoesAway() {
        AppForTests app({.apiResultTime = std::chrono::milliseconds(1)});
        openApiAccess(app);
        choose(app, u"Direct"_s, u"Test"_s);
        app.waitForRequest(u"TestApiAccessMethodById"_s);
        QTRY_COMPARE(statusOf(app, u"Direct"_s), u"In use"_s);
    }

    void explainsTheMethods() {
        AppForTests app;
        openApiAccess(app);
        const QStringList texts{
            u"This can be useful when you are not affected by censorship."_s,
            u"This can be useful if the API is censored but Mullvad’s bridge servers are not."_s,
            u"If you are not connected to the Mullvad VPN, then the Encrypted DNS proxy will use "
            u"your own "
            "non-VPN IP when connecting. The DoH servers are hosted by one of the following "
            "providers: Quad9 or Cloudflare."_s,
            u"The app communicates with a Mullvad API server via Domain fronting."_s};
        // The first one is that of the page.
        for (int i = 0; i < texts.size(); ++i) {
            app.click(app.items(u"InfoButton"_s).at(i + 1));
            app.waitFor(texts[i]);
            app.press(Qt::Key_Escape);
            QTRY_VERIFY(!app.has(texts[i]));
        }
    }

    void deletesAMethodOfTheUser() {
        AppForTests app(u"api-methods"_s);
        openApiAccess(app);
        choose(app, u"Local"_s, u"Delete"_s);
        app.waitFor(u"Delete Local?"_s);
        QVERIFY(!app.has(u"The in use API access method will change."_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Delete Local?"_s));
        QCOMPARE(methods(app).custom.size(), 3);
        choose(app, u"Remote"_s, u"Use"_s);
        QTRY_COMPARE(app.session.service.currentAccessMethod().name, u"Remote"_s);
        choose(app, u"Remote"_s, u"Delete"_s);
        app.waitFor(u"The in use API access method will change."_s);
        app.click(u"Delete"_s, QAccessible::Button);
        QTRY_VERIFY(!app.has(u"Remote"_s, QAccessible::ListItem));
        QCOMPARE(methods(app).custom.size(), 2);
    }

    void saysWhenTheAskedMethodComesIntoUse() {
        AppForTests app(u"api-methods"_s);
        openApiAccess(app);
        app.service.holdNext(u"TestApiAccessMethodById"_s);
        choose(app, u"Remote"_s, u"Use"_s);
        choose(app, u"Remote"_s, u"Delete"_s);
        app.waitFor(u"Delete Remote?"_s);
        const auto inUse = u"The in use API access method will change."_s;
        QVERIFY(!app.has(inUse));
        app.release(u"TestApiAccessMethodById"_s);
        app.waitFor(inUse);
        QVERIFY(app.has(u"Delete Remote?"_s));
    }

    void addsAMethod() {
        AppForTests app;
        openNewMethod(app);
        QCOMPARE(app.focusName(), u"Add method"_s);
        QVERIFY(!app.isEnabled(u"Add"_s));
        fillShadowsocks(app);
        QVERIFY(app.isEnabled(u"Add"_s));
        app.service.holdNext(u"TestCustomApiAccessMethod"_s);
        app.click(u"Add"_s);
        app.waitFor(u"Testing method..."_s);
        QVERIFY(!app.isEnabled(u"Save"_s));
        app.release(u"TestCustomApiAccessMethod"_s);
        waitForPage(app, Route::ApiAccessMethods);
        app.waitFor(u"Mine"_s);
        const auto added = methods(app).custom.value(0);
        QVERIFY(added.enabled);
        QCOMPARE(std::get<Shadowsocks>(std::get<Proxy>(added.method)),
                 (Shadowsocks{.ip = u"192.0.2.82"_s, .port = 8388, .cipher = u"aes-256-gcm"_s}));
    }

    void asksBeforeItSavesWhatDoesNotWork() {
        AppForTests app;
        openNewMethod(app);
        fillShadowsocks(app);
        setReachable(app, false);
        app.click(u"Add"_s);
        app.waitFor(u"API unreachable, add anyway?"_s);
        QVERIFY(app.has(u"The API could not be reached using the Mine method."_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"API unreachable, add anyway?"_s));
        QCOMPARE(app.route(), Route::EditApiAccessMethods);
        QCOMPARE(valueOf(app, u"Name"_s), u"Mine"_s);
        QVERIFY(methods(app).custom.isEmpty());
        app.click(u"Add"_s);
        app.waitFor(u"API unreachable, add anyway?"_s);
        QTRY_VERIFY(app.isEnabled(u"Save"_s));
        app.click(u"Save"_s);
        waitForPage(app, Route::ApiAccessMethods);
        QTRY_COMPARE(methods(app).custom.size(), 1);
    }

    void aCancelledTestSavesNothing() {
        AppForTests app;
        openNewMethod(app);
        fillShadowsocks(app);
        app.service.holdNext(u"TestCustomApiAccessMethod"_s);
        app.click(u"Add"_s);
        app.waitFor(u"Testing method..."_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Testing method..."_s));
        app.release(u"TestCustomApiAccessMethod"_s);
        // Another question comes and goes after the late answer.
        setReachable(app, false);
        app.click(u"Add"_s);
        app.waitFor(u"API unreachable, add anyway?"_s);
        QVERIFY(!app.service.takeCalls().contains(u"AddApiAccessMethod"_s));
    }

    void whatIsAboutToBeSavedCanNotBeCancelled() {
        AppForTests app({.apiReachableTime = std::chrono::minutes(2)});
        openNewMethod(app);
        fillShadowsocks(app);
        app.click(u"Add"_s);
        app.waitFor(u"API reachable, adding method…"_s);
        QTRY_VERIFY(!app.isEnabled(u"Save"_s));
        app.press(Qt::Key_Escape);
        QTest::qWait(0);
        app.waitFor(u"API reachable, adding method…"_s);
        QCOMPARE(app.route(), Route::EditApiAccessMethods);
    }

    // The old app lost the error and what was typed.
    void staysWhenTheServiceDoesNotTakeIt_data() {
        QTest::addColumn<QString>("code");
        QTest::addColumn<QString>("error");
        QTest::newRow("name") << u"ALREADY_EXISTS"_s << nameTaken;
        QTest::newRow("other") << u"INTERNAL"_s << u"Could not save changes. Try again."_s;
    }
    void staysWhenTheServiceDoesNotTakeIt() {
        QFETCH(QString, code);
        QFETCH(QString, error);
        AppForTests app;
        openNewMethod(app);
        fillShadowsocks(app);
        const auto places = placesOf(app, u"ActionButton"_s);
        app.service.failNext(u"AddApiAccessMethod"_s, code);
        app.click(u"Add"_s);
        app.waitFor(error);
        QTRY_VERIFY(!app.has(u"Testing method..."_s) && !app.has(u"Save"_s));
        QCOMPARE(app.route(), Route::EditApiAccessMethods);
        QCOMPARE(valueOf(app, u"Name"_s), u"Mine"_s);
        QCOMPARE(placesOf(app, u"ActionButton"_s), places);
        QVERIFY(app.isEnabled(u"Add"_s));
        // It is still not saved, so leaving asks.
        app.press(Qt::Key_Escape);
        app.waitFor(u"Discard changes?"_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Discard changes?"_s));
        replace(app, u"Name"_s, u"Other"_s);
        QCOMPARE(errorText(app), QString());
        app.click(u"Add"_s);
        waitForPage(app, Route::ApiAccessMethods);
        QTRY_COMPARE(methods(app).custom.size(), 1);
        QCOMPARE(methods(app).custom[0].name, u"Other"_s);
    }

    void nobodyLeavesWhileItSaves() {
        AppForTests app;
        openNewMethod(app);
        fillShadowsocks(app);
        app.service.holdNext(u"AddApiAccessMethod"_s);
        app.click(u"Add"_s);
        app.waitForRequest(u"AddApiAccessMethod"_s);
        // The dialog about the test is gone, so the keys reach the page.
        QTRY_VERIFY(!app.has(u"Save"_s));
        // Not even a question, because it is being saved.
        app.press(Qt::Key_Escape);
        QVERIFY(!app.has(u"Discard changes?"_s));
        app.click(u"Settings"_s, QAccessible::Button);
        QVERIFY(!app.has(u"Discard changes?"_s));
        QCOMPARE(app.route(), Route::EditApiAccessMethods);
        app.service.release(u"AddApiAccessMethod"_s);
        waitForPage(app, Route::ApiAccessMethods);
    }

    void changesAMethod() {
        AppForTests app(u"api-methods"_s);
        openApiAccess(app);
        app.click(u"Remote"_s, QAccessible::CheckBox);
        QTRY_VERIFY(!app.isChecked(u"Remote"_s));
        choose(app, u"Remote"_s, u"Edit"_s);
        waitForPage(app, Route::EditApiAccessMethods);
        QVERIFY(app.has(u"Edit method"_s));
        QCOMPARE(valueOf(app, u"Server"_s), u"192.0.2.81"_s);
        QCOMPARE(valueOf(app, u"Username"_s), u"user"_s);
        QVERIFY(app.isChecked(u"Authentication"_s));
        // Nothing has changed, so nothing is asked.
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::ApiAccessMethods);
        choose(app, u"Remote"_s, u"Edit"_s);
        waitForPage(app, Route::EditApiAccessMethods);
        pressRow(app, u"Authentication"_s);
        QTRY_VERIFY(!app.has(u"Username"_s));
        // Its own name is no other one.
        replace(app, u"Name"_s, u"Shadow"_s);
        QCOMPARE(errorText(app), nameTaken);
        QVERIFY(!app.isEnabled(u"Save"_s));
        replace(app, u"Name"_s, u"Remote"_s);
        QCOMPARE(errorText(app), QString());
        app.click(u"Save"_s, QAccessible::Button);
        waitForPage(app, Route::ApiAccessMethods);
        QTRY_VERIFY(!std::get<Socks5Remote>(std::get<Proxy>(methods(app).custom[1].method)).login);
        QVERIFY(!methods(app).custom[1].enabled);
    }

    void asksBeforeChangesAreLost_data() {
        QTest::addColumn<QString>("button");
        QTest::newRow("Cancel") << u"Cancel"_s;
        QTest::newRow("Back") << u"Back"_s;
        QTest::newRow("gear") << u"Settings"_s;
    }
    void asksBeforeChangesAreLost() {
        QFETCH(QString, button);
        AppForTests app;
        openNewMethod(app);
        setType(app, Qt::Key_End);
        app.waitFor(u"TCP"_s);
        app.click(button, QAccessible::Button);
        app.waitFor(u"Discard changes?"_s);
        app.click(u"Keep editing"_s);
        QTRY_VERIFY(!app.has(u"Discard changes?"_s));
        QCOMPARE(app.route(), Route::EditApiAccessMethods);
        app.click(button, QAccessible::Button);
        app.waitFor(u"Discard changes?"_s);
        app.click(u"Discard"_s);
        QTRY_VERIFY(app.route() != Route::EditApiAccessMethods);
    }

    void hasTheFieldsOfEachType() {
        AppForTests app;
        openNewMethod(app);
        const auto footer = placesOf(app, u"ActionButton"_s);
        QVERIFY(app.has(u"Cipher"_s) && app.has(u"Password"_s) && !app.has(u"Authentication"_s));
        QCOMPARE(app.description(u"Cipher"_s), u"aes-256-gcm"_s);
        setType(app, Qt::Key_Down);
        QTRY_VERIFY(app.has(u"Authentication"_s));
        QVERIFY(!app.has(u"Cipher"_s) && !app.has(u"Password"_s));
        pressRow(app, u"Authentication"_s);
        QTRY_VERIFY(app.has(u"Username"_s) && app.has(u"Password"_s));
        setType(app, Qt::Key_Down);
        QTRY_VERIFY(app.has(u"Local SOCKS5 server"_s) && !app.has(u"Username"_s));
        app.control(u"TCP"_s)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Right);
        QTRY_COMPARE(app.focusName(), u"UDP"_s);
        QVERIFY(app.control(u"UDP"_s)->property("checked").toBool());
        QCOMPARE(placesOf(app, u"ActionButton"_s), footer);
        app.click(app.items(u"InfoButton"_s).first());
        app.waitFor(u"The TCP port where your local SOCKS5 server is listening."_s);
    }

    void nothingMovesWithAnError() {
        for (const QSize size : {QSize(800, 640), QSize(640, 480)}) {
            AppForTests app;
            app.resize(size);
            openNewMethod(app);
            const auto footer = placesOf(app, u"ActionButton"_s);
            const auto rows = placesOf(app, u"FormRow"_s);
            const auto page = placesOf(app, u"ScrollArea"_s);
            app.fill(u"Name"_s, u"Mine"_s);
            app.click(u"Server"_s, QAccessible::EditableText);
            app.type(u"nonsense"_s);
            QCOMPARE(errorText(app), u"Please enter a valid IPv4 or IPv6 address."_s);
            QVERIFY(app.has(errorText(app)));
            QCOMPARE(placesOf(app, u"FormRow"_s), rows);
            QCOMPARE(placesOf(app, u"ScrollArea"_s), page);
            QCOMPARE(placesOf(app, u"ActionButton"_s), footer);
        }
    }

    void saysWhenTheMethodIsGone() {
        AppForTests app(u"api-methods"_s);
        openApiAccess(app);
        choose(app, u"Local"_s, u"Edit"_s);
        waitForPage(app, Route::EditApiAccessMethods);
        replace(app, u"Name"_s, u"Changed"_s);
        app.showScene(u"logged-in"_s);
        app.waitFor(u"Failed to open method"_s);
        QVERIFY(!app.has(u"Name"_s) && !app.has(u"Save"_s));
        QCOMPARE(app.control(u"Failed to open method"_s)->property("color").value<QColor>(),
                 QColor(u"#f5efe6"_s));
        // Nothing is left to lose.
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::ApiAccessMethods);
    }

    void waitsForTheCiphers() {
        AppForTests app({.startService = false});
        app.service.start(u"logged-in"_s);
        app.service.holdNext(u"ShadowsocksCiphers"_s);
        app.release(u"ShadowsocksCiphers"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        openNewMethod(app);
        QCOMPARE(app.description(u"Cipher"_s), u"aes-256-gcm"_s);
        // Another service has others. The choice stays.
        app.service.control(
            u"answer"_s,
            {{u"call"_s, u"ShadowsocksCiphers"_s},
             {u"type"_s, u"Shadowsocks.Ciphers"_s},
             {u"value"_s, QJsonObject{{u"ciphers"_s,
                                       QJsonArray{QJsonObject{{u"name"_s, u"aes-128-gcm"_s}}}}}}});
        fillShadowsocks(app);
        app.session.client.giveUp(u"a test"_s);
        app.session.client.open();
        QTRY_COMPARE(app.session.service.shadowsocksCiphers(), QStringList{u"aes-128-gcm"_s});
    }
};

QTEST_MAIN(ApiAccessTest)
#include "tst_api-access.moc"
