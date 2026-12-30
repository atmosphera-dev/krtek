// SPDX-License-Identifier: GPL-3.0-or-later
// What is there on every page: notices, account, Back, dialogs, and how pages change. From
// test/e2e/mocked/main-layout, notifications, forced-motion, escape and time-left.
#include "app-for-tests.h"

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

// Title and text of the notice, without the tags of a link.
QString noticeText(AppForTests &app) {
    auto *box = app.item(u"notice"_s);
    auto *note = app.item(u"note"_s);
    if (note->isVisible())
        return note->property("text").toString();
    if (!box->isVisible())
        return {};
    static const QRegularExpression tags(u"<[^>]*>"_s);
    return (box->property("title").toString() + u": "_s + box->property("text").toString())
        .remove(tags);
}

void waitForPage(AppForTests &app, Route route) {
    QTRY_VERIFY(app.route() == route && app.items(u"Page"_s).size() == 1);
}

bool isDialogOpen(AppForTests &app) {
    return app.has(u"Back"_s, QAccessible::Button) && !app.items(u"ButtonPair"_s).isEmpty();
}

QUrl url(const QString &text) {
    return QUrl(text);
}

} // namespace

class FrameTest : public QObject {
    Q_OBJECT

private slots:
    void warnsBeforeTheTimeIsOver() {
        AppForTests app(u"close-to-expiry"_s);
        QTRY_COMPARE(noticeText(app),
                     u"ACCOUNT CREDIT EXPIRES SOON: 1 day left. Buy more credit."_s);
        app.click(u"Open URL"_s);
        QTRY_COMPARE(app.openedLinks.size(), 1);
        QVERIFY(
            app.openedLinks.first().toString().startsWith(u"https://mullvad.net/account/?token="));
        QVERIFY(app.openedLinks.first().query().size() > 6);
    }

    void namesAPortThatIsNotOffered() {
        AppForTests app(u"blocked"_s);
        QCOMPARE(noticeText(app),
                 u"Unable to start tunnel connection. Please send a problem report."_s);
        app.service.control(
            u"change_settings"_s,
            {{u"value"_s,
              QJsonObject{{u"obfuscation_settings"_s,
                           QJsonObject{{u"wireguard_port"_s, QJsonObject{{u"port"_s, 1}}}}}}}});
        QTRY_VERIFY(noticeText(app).startsWith(u"The selected WireGuard port is not supported"));
        // Leaking traffic is more important.
        app.showScene(u"not-blocked"_s);
        QVERIFY(noticeText(app).startsWith(u"NETWORK TRAFFIC MIGHT BE LEAKING"));
    }

    void tellsAboutUpdatesAndTakesItBack() {
        AppForTests app;
        QCOMPARE(noticeText(app), QString());
        app.showScene(u"upgrade-available"_s);
        QVERIFY(noticeText(app).startsWith(u"UPDATE AVAILABLE"));
        QVERIFY(!app.has(u"Close notification"_s));
        auto *box = app.item(u"notice"_s);
        QMetaObject::invokeMethod(box, "linkActivated", Q_ARG(QString, u"a"_s));
        QTRY_COMPARE(app.openedLinks,
                     QList{url(u"https://github.com/atmosphera-dev/krtek/releases"_s)});
        app.showScene(u"logged-in"_s);
        QCOMPARE(noticeText(app), QString());
        app.showScene(u"beta-available"_s);
        QVERIFY(noticeText(app).startsWith(u"BETA UPDATE AVAILABLE"));
        app.click(u"Close notification"_s);
        QCOMPARE(noticeText(app), QString());
        QVERIFY(!app.preferences.values().updateDismissedForVersion.isEmpty());
        app.showScene(u"unsupported-version"_s);
        QVERIFY(noticeText(app).startsWith(u"UNSUPPORTED VERSION"));
    }

    void tellsAboutTheChangesOnce() {
        AppForTests app({.changesSeen = false});
        QVERIFY(noticeText(app).startsWith(u"NEW VERSION INSTALLED"));
        QMetaObject::invokeMethod(app.item(u"notice"_s), "linkActivated", Q_ARG(QString, u"a"_s));
        waitForPage(app, Route::Changelog);
        QCOMPARE(noticeText(app), QString());
    }

    void tellsAboutANewDevice() {
        AppForTests app;
        app.session.account.setNewDevice(true);
        QCOMPARE(noticeText(app),
                 u"NEW DEVICE CREATED: This device is now named Happy Mole. See more "
                 "under Manage devices in Account."_s);
        app.click(u"Close notification"_s);
        QCOMPARE(noticeText(app), QString());
        app.session.account.setNewDevice(true);
        QMetaObject::invokeMethod(app.item(u"notice"_s), "linkActivated", Q_ARG(QString, u"a"_s));
        waitForPage(app, Route::ManageDevices);
    }

    // X-02: the old app compared the settings with themselves.
    void asksAgainForUpdatesWhenBetaVersionsAreWanted() {
        AppForTests app;
        // The app also asks when it starts. An answer to a later question shows that this is over.
        const auto forgetCalls = [&app] {
            waitFor(app.session.client.getVersionInfo());
            app.service.takeCalls();
        };
        const auto change = [&app](const QString &setting) {
            app.service.control(u"change_settings"_s, {{u"value"_s, QJsonObject{{setting, true}}}});
        };
        forgetCalls();
        change(u"show_beta_releases"_s);
        waitForCall(app.service, u"GetVersionInfo"_s);
        forgetCalls();
        change(u"allow_lan"_s);
        QTRY_VERIFY(app.session.service.settings().allowLan);
        waitFor(app.session.client.getAccountHistory());
        QVERIFY(!app.service.takeCalls().contains(u"GetVersionInfo"_s));
    }

    void unblocksTheInternet() {
        AppForTests app(u"logged-out-locked-down"_s);
        app.service.holdNext(u"SetLockdownMode"_s);
        app.click(u"Unblock"_s);
        QVERIFY(!app.isEnabled(u"Unblock"_s));
        app.release(u"SetLockdownMode"_s);
        QTRY_COMPARE(noticeText(app), QString());
        QVERIFY(!app.session.service.settings().lockdownMode);
        app.showScene(u"logged-out-blocked"_s);
        app.service.takeCalls();
        app.click(u"Unblock"_s);
        QTRY_COMPARE(noticeText(app), QString());
        QCOMPARE(app.waitForRequest(u"DisconnectTunnel"_s), u"desktop gui-login-unblock"_s);
        app.showScene(u"locked-down"_s);
        QVERIFY(!app.has(u"Unblock"_s));
    }

    void opensTheSettingThatBlocks() {
        AppForTests app(u"locked-down"_s);
        // The link of the notice is reached with the keyboard too.
        QCOMPARE(
            noticeText(app),
            u"BLOCKING INTERNET: Turn on Mullvad, or turn off Lockdown mode, to unblock the internet."_s);
        app.control(u"Turn on Mullvad, or turn off Lockdown mode, to unblock the internet."_s,
                    QAccessible::Link)
            ->forceActiveFocus();
        app.press(Qt::Key_Return);
        waitForPage(app, Route::AutoConnect);
    }

    void addsTime() {
        AppForTests app(u"out-of-time"_s);
        app.click(u"Add time"_s);
        waitForPage(app, Route::Expired);
    }

    void leavesARemovedDevice() {
        AppForTests app(u"removed-device"_s);
        app.service.takeCalls();
        app.click(u"Go to login"_s);
        waitForPage(app, Route::Login);
        QCOMPARE(app.waitForRequest(u"LogoutAccount"_s), u"desktop gui-device-revoked"_s);
    }

    void asksBeforeLoginUnblocksTheInternet() {
        AppForTests app(u"removed-device-blocked"_s);
        app.service.takeCalls();
        app.click(u"Log in"_s, QAccessible::Button);
        QTRY_VERIFY(isDialogOpen(app));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!isDialogOpen(app));
        QCOMPARE(app.route(), Route::Main);
        QVERIFY(!app.service.takeCalls().contains(u"LogoutAccount"_s));
        app.click(u"Log in"_s, QAccessible::Button);
        QTRY_VERIFY(isDialogOpen(app));
        app.click(app.items(u"ButtonPair"_s).first()->findChildren<QQuickItem *>().last());
        app.press(Qt::Key_Escape);
    }

    // Nothing is unblocked while the old session is still there.
    void staysBlockedWhenLoggingOutFails() {
        AppForTests app(u"removed-device-blocked"_s);
        app.service.failNext(u"LogoutAccount"_s, u"UNAVAILABLE"_s);
        app.service.takeCalls();
        app.click(u"Go to login"_s);
        waitForCall(app.service, u"LogoutAccount"_s);
        QTRY_VERIFY(app.isEnabled(u"Go to login"_s));
        QCOMPARE(app.route(), Route::Main);
        QVERIFY(!app.service.takeCalls().contains(u"DisconnectTunnel"_s));
        QCOMPARE(app.session.connection.state().phase, tunnel::Phase::Error);
    }

    void helpsWithAnError() {
        AppForTests app(u"not-blocked"_s);
        app.click(u"Troubleshoot"_s);
        QTRY_VERIFY(app.has(
            u"This error can happen when something other than Krtek is actively updating the DNS."_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!isDialogOpen(app));
        QCOMPARE(app.focusName(), u"Troubleshoot"_s);
        app.click(u"Troubleshoot"_s);
        QTRY_VERIFY(app.has(u"Send problem report"_s));
        app.click(u"Send problem report"_s);
        waitForPage(app, Route::ProblemReport);
        QVERIFY(!isDialogOpen(app));
    }

    // Dialogs lie over both columns.
    void centersDialogsOnTheWindow() {
        AppForTests app(u"not-blocked"_s);
        app.click(u"Troubleshoot"_s);
        for (const auto &size : {QSize(800, 640), QSize(640, 480), QSize(1200, 900)}) {
            app.resize(size);
            auto *dialog = app.control(
                u"This error can happen when something other than Krtek is actively updating the DNS."_s,
                QAccessible::Dialog);
            const auto place = dialog->mapRectToScene(QRectF({}, dialog->size()));
            QVERIFY(qAbs(place.center().x() - size.width() / 2.0) <= 1);
            QVERIFY(qAbs(place.center().y() - size.height() / 2.0) <= 1);
        }
    }

    void theTimeGoesOnByItself() {
        auto now = QDateTime::currentDateTimeUtc().addSecs(3600);
        AppForTests app({.clock = [&now] { return now; }});
        QTRY_COMPARE(app.description(u"Account settings"_s), u"Happy Mole 29 days left"_s);
        // The app has also asked when the window became active.
        waitFor(app.session.client.getExpiry(app.session.service.device().accountNumber));
        now = now.addDays(1);
        // An hour is over.
        app.session.account.findChild<QTimer *>()->start(0);
        QTRY_COMPARE(app.description(u"Account settings"_s), u"Happy Mole 28 days left"_s);
        // The clock of the computer is changed.
        now = now.addDays(40);
        QTRY_COMPARE(app.description(u"Account settings"_s), u"Happy Mole Out of time"_s);
        QVERIFY(noticeText(app).startsWith(u"Out of time"));
        now = now.addDays(-40);
        QTRY_COMPARE(app.description(u"Account settings"_s), u"Happy Mole 28 days left"_s);
        QCOMPARE(noticeText(app), QString());
    }

    void opensWhatIsInTheFrame() {
        AppForTests app;
        app.click(u"Settings"_s, QAccessible::Button);
        waitForPage(app, Route::Settings);
        const auto length = app.session.navigation.length();
        app.click(u"Settings"_s, QAccessible::Button);
        QCOMPARE(app.session.navigation.length(), length);
        app.click(u"Account settings"_s);
        waitForPage(app, Route::Account);
        app.click(u"Back"_s);
        waitForPage(app, Route::Settings);
        app.press(Qt::Key_Left, Qt::AltModifier);
        waitForPage(app, Route::Main);
        QVERIFY(!app.has(u"Back"_s));
        app.press(Qt::Key_Escape);
        QCOMPARE(app.route(), Route::Main);
        QCOMPARE(app.items(u"Page"_s).size(), 1);
    }

    void readsTheTitleOfANewPage() {
        AppForTests app(u"connected"_s);
        app.takeAnnouncements();
        app.click(u"Connection details"_s);
        waitForPage(app, Route::ConnectionDetails);
        QCOMPARE(app.focusName(), u"Connection details"_s);
        QCOMPARE(app.takeAnnouncements(), QStringList{u"Connection details, View loaded"_s});
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::Main);
        QCOMPARE(app.takeAnnouncements(), QStringList{u"Krtek, View loaded"_s});
        app.showScene(u"offline"_s);
        const auto read = app.takeAnnouncements();
        QCOMPARE(read.size(), 2);
        QVERIFY(read.contains(u"Blocked"_s));
        QVERIFY(read.contains(
            u"Your device is offline. The tunnel will automatically connect once your "
            "device is back online."_s));
        app.showScene(u"locked-down"_s);
        QVERIFY(app.takeAnnouncements().contains(
            u"BLOCKING INTERNET. Turn on Mullvad, or turn off Lockdown mode, to unblock the "
            "internet."_s));
    }

    void theKeyboardReachesEverythingThatCanBeUsed() {
        AppForTests app(u"logged-out"_s);
        app.control(u"Settings"_s, QAccessible::Button)->forceActiveFocus(Qt::TabFocusReason);
        QStringList reached{app.focusName()};
        do {
            app.press(Qt::Key_Tab);
            reached << app.focusName();
        } while (reached.last() != reached.first() && reached.size() < 20);
        QCOMPARE(reached, (QStringList{u"Settings"_s, u"Log in"_s, u"Log in"_s,
                                       u"Add WireGuard tunnel"_s, u"Settings"_s}));
        app.press(Qt::Key_Backtab, Qt::ShiftModifier);
        QCOMPARE(app.focusName(), u"Add WireGuard tunnel"_s);
        app.press(Qt::Key_Return);
        waitForPage(app, Route::WireGuardSettings);
    }

    void everyControlHasANameAndARole() {
        AppForTests app;
        for (const auto &scene :
             {u"both-connected"_s, u"not-blocked"_s, u"removed-device-blocked"_s,
              u"logged-out-locked-down"_s, u"beta-available"_s}) {
            app.showScene(scene);
            for (auto *item : app.items(u"BaseButton"_s)) {
                auto *interface = QAccessible::queryAccessibleInterface(item);
                QVERIFY(interface);
                QVERIFY2(!interface->text(QAccessible::Name).isEmpty(),
                         item->metaObject()->className());
                QVERIFY(interface->role() == QAccessible::Button ||
                        interface->role() == QAccessible::CheckBox);
            }
        }
    }

    void onlyTheRightColumnMoves() {
        AppForTests app;
        app.mainWindow.setReducedMotion(false);
        auto *gear = app.control(u"Settings"_s, QAccessible::Button);
        const auto place = gear->mapToScene({});
        auto *host = app.items(u"PageHost"_s).first();
        app.click(gear);
        QTRY_VERIFY(host->property("sliding").toBool());
        QTRY_COMPARE(app.items(u"Page"_s).size(), 2);
        qreal last = 1;
        bool hasMoved = false;
        while (host->property("sliding").toBool()) {
            QCOMPARE(gear->mapToScene({}), place);
            const auto pages = app.items(u"Page"_s);
            if (pages.size() == 2) {
                const qreal x = pages.last()->mapToItem(host, QPointF()).x() / host->width();
                QVERIFY(x <= last);
                last = x;
                hasMoved = hasMoved || (x > 0 && x < 1);
                // The page that leaves is not seen through it: there is a row of its at this height.
                const int left = qCeil(pages.last()->mapToScene(QPointF()).x());
                if (left < app.window.width() - 10)
                    QCOMPARE(app.window.grabWindow().pixelColor(left + 3, 143), QColor(Qt::black));
            }
            QTest::qWait(10);
        }
        QVERIFY(hasMoved);
        waitForPage(app, Route::Settings);
        QCOMPARE(app.items(u"Page"_s).first()->mapToItem(host, QPointF()), QPointF());
    }

    void takesClicksInTheLeftColumnWhileAPageSlides() {
        AppForTests app;
        app.mainWindow.setReducedMotion(false);
        app.click(u"Settings"_s, QAccessible::Button);
        QTRY_COMPARE(app.items(u"Page"_s).size(), 2);
        app.click(u"Account settings"_s);
        waitForPage(app, Route::Account);
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::Settings);
    }

    void comesBackToWhereTheUserWas() {
        AppForTests app(u"connected-with-all-features"_s);
        app.resize({640, 480});
        app.click(u"Active features"_s);
        waitForPage(app, Route::ActiveFeatures);
        app.control(u"MTU"_s)->forceActiveFocus(Qt::TabFocusReason);
        const auto position = [&app] {
            return app.items(u"ScrollArea"_s).first()->property("contentY").toReal();
        };
        const qreal before = position();
        QVERIFY(before > 100);
        app.press(Qt::Key_Return);
        waitForPage(app, Route::VpnSettings);
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::ActiveFeatures);
        QCOMPARE(position(), before);
    }

    void aHiddenWindowGoesBackToItsFirstPage() {
        AppForTests app({.resetDelay = std::chrono::milliseconds(1)});
        app.click(u"Settings"_s, QAccessible::Button);
        waitForPage(app, Route::Settings);
        app.window.hide();
        QTRY_COMPARE(app.session.navigation.current().route, Route::Main);
    }

    void readsWhatMayHaveChangedWhenTheUserComesBack() {
        AppForTests app;
        app.service.takeCalls();
        app.window.hide();
        app.window.show();
        app.window.requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(&app.window));
        waitForCall(app.service, u"GetVersionInfo"_s);
    }

    void changesTheLanguageAtOnce() {
        AppForTests app(u"connected"_s);
        app.catalog.setLanguage(u"de"_s);
        QCOMPARE(app.item(u"headline"_s)->property("text").toString(), u"Verbunden"_s);
        QVERIFY(app.has(u"Einstellungen"_s));
    }

    void connectsAtTheStartWhenTheUserWantsThat() {
        AppForTests app({.preferences = [](auto &values) { values.autoConnect = true; }});
        QTRY_COMPARE(app.item(u"headline"_s)->property("text").toString(), u"Connected"_s);
        AppForTests expired({.scene = u"out-of-time"_s,
                             .preferences = [](auto &values) { values.autoConnect = true; }});
        QCOMPARE(expired.item(u"headline"_s)->property("text").toString(), u"Disconnected"_s);
    }
    // The page that leaves can't be used any more, and the next one not yet.
    void keysDoNothingWhilePagesSlide() {
        AppForTests app(u"connected"_s);
        app.mainWindow.setReducedMotion(false);
        auto *row = app.control(u"Connection details"_s);
        row->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Return);
        auto *host = app.item(u"page-host"_s);
        QTRY_VERIFY(host->property("sliding").toBool());
        app.press(Qt::Key_Return);
        QTRY_VERIFY(!host->property("sliding").toBool());
        QTRY_COMPARE(app.route(), Route::ConnectionDetails);
        app.session.navigation.pop();
        QCOMPARE(app.route(), Route::Main);
    }
};

QTEST_MAIN(FrameTest)
#include "tst_frame.moc"
