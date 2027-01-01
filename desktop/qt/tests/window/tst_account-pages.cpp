// SPDX-License-Identifier: GPL-3.0-or-later
// Logging in, the account and its devices. The cases of login.spec.ts, too-many-devices.spec.ts,
// account.spec.ts and manage-devices.spec.ts.
#include "app-for-tests.h"
#include "device-list.h"
#include "login-controller.h"
#include "manage-devices-controller.h"
#include "other-account.h"
#include "too-many-devices-controller.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString number = u"1234123412341234"_s;
const QString shownNumber = u"1234 1234 1234 1234"_s;
const QString forgetButton = u"Forget account number 1234 1234 1234 1234"_s;
const QString savedButton = u"Login with account number 1234 1234 1234 1234"_s;
const QString digits = u"Enter account number digits"_s;

void click(AppForTests &app, const QString &name) {
    app.waitFor(name);
    app.click(name, QAccessible::Button);
}

void openLogin(AppForTests &app) {
    // The one in the frame, and not the row of the page.
    app.click(app.items(u"AccountButton"_s).first());
    QTRY_COMPARE(app.route(), Route::Login);
}

void openAccount(AppForTests &app) {
    click(app, u"Account settings"_s);
    QTRY_COMPARE(app.route(), Route::Account);
}

void openDevices(AppForTests &app) {
    openAccount(app);
    click(app, u"Manage devices"_s);
    QTRY_COMPARE(app.route(), Route::ManageDevices);
}

void openConfirmation(AppForTests &app) {
    openAccount(app);
    click(app, u"More actions"_s);
    app.click(u"Delete account"_s, QAccessible::MenuItem);
    QTRY_COMPARE(app.route(), Route::DeleteAccount);
    QVERIFY(!app.isEnabled(u"Continue"_s));
    app.click(app.items(u"Checkbox"_s).first());
    click(app, u"Continue"_s);
    QTRY_COMPARE(app.route(), Route::DeleteAccountConfirmation);
}

QString typed(AppForTests &app) {
    return app.control(u"Account number"_s, QAccessible::EditableText)->property("text").toString();
}

QStringList written;
QtMessageHandler printMessage = nullptr;

} // namespace

class AccountPagesTest : public QObject {
    Q_OBJECT

private slots:
    void logsInWithAButton() {
        AppForTests app({.scene = u"first-start"_s, .loginResultTime = std::chrono::hours(1)});
        openLogin(app);
        QCOMPARE(app.focusName(), u"Account number"_s);
        app.type(u"12341234"_s);
        // Too short, and nobody creates an account by mistake now.
        QVERIFY(!app.items(u"ActionButton"_s).first()->isEnabled());
        QVERIFY(!app.isEnabled(u"Create new account"_s));
        app.type(u"12341234"_s);
        QCOMPARE(typed(app), shownNumber);

        app.service.holdNext(u"LoginAccount"_s);
        app.click(app.items(u"ActionButton"_s).first());
        QVERIFY(app.has(u"Logging in..."_s));
        QVERIFY(app.has(u"Checking account number"_s));
        QVERIFY(!app.items(u"ActionButton"_s).first()->isEnabled());
        app.takeAnnouncements();
        app.release(u"LoginAccount"_s);
        app.waitFor(u"Logged in"_s);
        QVERIFY(app.takeAnnouncements().contains(u"Logged in"_s));
        QCOMPARE(app.description(u"Account number"_s), u"Valid account number"_s);
    }

    void logsInWithEnter() {
        AppForTests app(u"first-start"_s);
        openLogin(app);
        app.type(u"123456789"_s);
        app.press(Qt::Key_Return);
        QVERIFY(!app.service.takeCalls().contains(u"LoginAccount"_s));
        app.type(u"0"_s);
        app.press(Qt::Key_Return);
        QCOMPARE(app.waitForRequest(u"LoginAccount"_s), u"1234567890"_s);
        // It doesn't exist. The field has the focus again, and typing takes the error away.
        app.waitFor(u"Invalid account number"_s);
        QCOMPARE(app.focusName(), u"Account number"_s);
        app.type(u"1"_s);
        QVERIFY(app.has(u"Log in"_s, QAccessible::Heading));
        QVERIFY(!app.has(u"Invalid account number"_s));
    }

    // Also when a button was used, because the number is what has to change.
    void goesToTheNumberAfterAFailure() {
        AppForTests app(u"logged-out"_s);
        openLogin(app);
        app.service.failNext(u"LoginAccount"_s, u"UNAVAILABLE"_s);
        click(app, savedButton);
        app.waitFor(u"Unable to reach API"_s);
        QCOMPARE(app.focusName(), u"Account number"_s);
        QCOMPARE(typed(app), shownNumber);
    }

    // A page that slides away would get the keys that are meant for the next one.
    void takesTheFocusOnlyWhileItIsOpen() {
        AppForTests app(u"logged-out"_s);
        app::LoginController page(app.session);
        const QSignalSpy failures(&page, &app::LoginController::loginFailed);
        const auto fail = [&app] {
            app.service.failNext(u"LoginAccount"_s, u"UNAVAILABLE"_s);
            app.session.account.logIn(number);
            QTRY_COMPARE(app.session.account.login().phase, account::LoginPhase::Failed);
        };
        fail();
        QCOMPARE(failures.size(), 0);
        openLogin(app);
        fail();
        QCOMPARE(failures.size(), 1);
    }

    void logsInWithTheSavedAccount() {
        AppForTests app(u"logged-out"_s);
        openLogin(app);
        click(app, savedButton);
        QCOMPARE(app.waitForRequest(u"LoginAccount"_s), number);
        QTRY_COMPARE(app.route(), Route::Main);
        QVERIFY(app.has(u"Account settings"_s));
    }

    void hidesTheNumber() {
        AppForTests app(u"first-start"_s);
        openLogin(app);
        app.type(u"1234"_s);
        click(app, u"Hide account number"_s);
        auto *field = app.control(u"Account number"_s, QAccessible::EditableText);
        QCOMPARE(field->property("displayText").toString(), u"••••"_s);
        click(app, u"Show account number"_s);
        QCOMPARE(field->property("displayText").toString(), u"1234"_s);
    }

    void warnsBeforeASavedAccountGetsLost() {
        AppForTests app(u"logged-out"_s);
        openLogin(app);
        const QString creating = u"You already have a saved account number, by creating a new "
                                 "account the saved account number will be removed from this "
                                 "device. This cannot be undone."_s;
        click(app, u"Create new account"_s);
        QVERIFY(app.has(creating, QAccessible::Dialog));
        // The button that changes nothing has the focus.
        QCOMPARE(app.focusName(), u"Cancel"_s);
        app.press(Qt::Key_Return);
        QTRY_VERIFY(!app.has(creating, QAccessible::Dialog));
        QVERIFY(!app.service.takeCalls().contains(u"CreateNewAccount"_s));

        const QString forgetting =
            u"Removing the saved account number from this device cannot be undone."_s;
        click(app, forgetButton);
        QVERIFY(app.has(forgetting, QAccessible::Dialog));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(forgetting, QAccessible::Dialog));
        QVERIFY(app.has(savedButton));
        // Escape was for the dialog, and not for the page.
        QCOMPARE(app.route(), Route::Login);
        click(app, forgetButton);
        click(app, u"Remove"_s);
        waitForCall(app.service, u"ClearAccountHistory"_s);
        QTRY_VERIFY(!app.has(savedButton));

        // Now there is nothing to lose.
        click(app, u"Create new account"_s);
        waitForCall(app.service, u"CreateNewAccount"_s);
        QTRY_COMPARE(app.route(), Route::Expired);
    }

    // X-13: the old app says nothing.
    void saysThatTheSavedAccountIsStillThere() {
        AppForTests app(u"logged-out"_s);
        openLogin(app);
        app.service.failNext(u"ClearAccountHistory"_s, u"UNAVAILABLE"_s);
        click(app, forgetButton);
        click(app, u"Remove"_s);
        app.waitFor(u"Unknown error"_s);
        QVERIFY(app.has(savedButton));
        QVERIFY(app.has(u"Log in"_s, QAccessible::Heading));
    }

    void removesADeviceToMakeRoom() {
        AppForTests app({.scene = u"too-many-devices"_s, .loginResultTime = std::chrono::hours(1)});
        openLogin(app);
        app.type(number);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::TooManyDevices);
        QCOMPARE(app.items(u"DeviceRow"_s).size(), 5);
        QVERIFY(!app.isEnabled(u"Continue with login"_s));

        click(app, u"Remove device named calm heron"_s);
        QVERIFY(app.has(u"Remove Calm Heron?"_s, QAccessible::Dialog));
        click(app, u"Back"_s);
        QTRY_VERIFY(!app.has(u"Remove Calm Heron?"_s, QAccessible::Dialog));
        app.takeAnnouncements();
        app.service.holdNext(u"RemoveDevice"_s);
        click(app, u"Remove device named calm heron"_s);
        click(app, u"Remove"_s);
        QTRY_VERIFY(!app.isEnabled(u"Remove device named calm heron"_s));
        QVERIFY(app.isEnabled(u"Remove device named tidy otter"_s));
        app.release(u"RemoveDevice"_s);
        app.waitFor(u"Super!"_s);
        QVERIFY(app.takeAnnouncements().contains(u"Super!"_s));
        QCOMPARE(app.items(u"DeviceRow"_s).size(), 4);

        click(app, u"Continue with login"_s);
        QTRY_COMPARE(app.route(), Route::Login);
        app.waitFor(u"Logged in"_s);
    }

    void hasRoomWithoutAnyDevice() {
        AppForTests app(u"too-many-devices"_s);
        openLogin(app);
        app.type(number);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::TooManyDevices);
        QVERIFY(!app.isEnabled(u"Continue with login"_s));
        // All of them go at once.
        app.service.control(
            u"event"_s, {{u"value"_s, QJsonObject{{u"remove_device"_s,
                                                   QJsonObject{{u"account_number"_s, number}}}}}});
        app.waitFor(u"Super!"_s);
        QVERIFY(app.isEnabled(u"Continue with login"_s));
    }

    void goesBackToTheLogin_data() {
        QTest::addColumn<bool>("withKey");
        QTest::newRow("button") << false;
        QTest::newRow("Escape") << true;
    }

    void goesBackToTheLogin() {
        QFETCH(const bool, withKey);
        AppForTests app(u"too-many-devices"_s);
        openLogin(app);
        app.type(number);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::TooManyDevices);
        if (withKey)
            app.press(Qt::Key_Escape);
        else
            app.click(app.items(u"ActionButton"_s).first());
        QTRY_COMPARE(app.route(), Route::Login);
        // Nobody else gets to see the number.
        QCOMPARE(typed(app), QString());
        QVERIFY(app.has(u"Log in"_s, QAccessible::Heading));
    }

    // The page keeps what it says until it is gone.
    void showsTheDevicesUntilThePageIsGone() {
        AppForTests app(u"too-many-devices"_s);
        app.session.account.logIn(number);
        QTRY_COMPARE(app.session.account.login().phase, account::LoginPhase::TooManyDevices);
        app::TooManyDevicesController leaving(app.session);
        app.session.account.cancelLogin();
        QVERIFY(!leaving.hasRoom());
        QCOMPARE(leaving.devices()->rowCount(), 5);
    }

    void saysThatADeviceCouldNotBeRemoved() {
        AppForTests app;
        openDevices(app);
        app.waitFor(u"Remove device named quick badger"_s);
        app.service.failNext(u"RemoveDevice"_s, u"UNAVAILABLE"_s);
        click(app, u"Remove device named quick badger"_s);
        click(app, u"Remove"_s);
        app.waitFor(u"Failed to remove device"_s);
        QVERIFY(app.has(u"Failed to remove device"_s, QAccessible::Dialog));
        click(app, u"Close"_s);
        QTRY_VERIFY(!app.has(u"Failed to remove device"_s));
        QVERIFY(app.isEnabled(u"Remove device named quick badger"_s));
    }

    void aFailureStaysUntilItIsClosed() {
        AppForTests app;
        waitFor(app.session.account.readDevices());
        app::DeviceList list(app.session);
        app.service.failNext(u"RemoveDevice"_s, u"UNAVAILABLE"_s);
        list.askToRemove(0);
        list.remove();
        QTRY_VERIFY(list.hasFailed());
        // Another one goes.
        list.askToRemove(0);
        list.remove();
        QTRY_COMPARE(list.rowCount(), 0);
        waitFor(app.session.client.getExpiry(number));
        QVERIFY(list.hasFailed());
        list.closeFailure();
        QVERIFY(!list.hasFailed());
    }

    void listsTheDevices() {
        AppForTests app;
        openDevices(app);
        app.waitFor(u"Quick Badger, Created: 2026-02-10"_s);
        // The one in use comes first, and can't be removed here.
        QVERIFY(app.has(u"Happy Mole, Created: 2026-01-10, Current device"_s));
        QVERIFY(!app.has(u"Remove device named happy mole"_s));
        // Somebody removes one elsewhere.
        const QString gone = app.session.account.devices().last().id;
        waitFor(app.session.client.removeDevice(number, gone));
        QTRY_VERIFY(!app.has(u"Quick Badger, Created: 2026-02-10"_s));
        QCOMPARE(app.items(u"DeviceRow"_s).size(), 1);
    }

    void readsTheDevicesOfTheNextAccount() {
        AppForTests app;
        openDevices(app);
        app.waitFor(u"Quick Badger, Created: 2026-02-10"_s);
        app.service.takeCalls();
        switchAccount(app);
        QCOMPARE(app.waitForRequest(u"ListDevices"_s), otherNumber);
        QVERIFY(!app.has(u"Quick Badger, Created: 2026-02-10"_s));
    }

    void aFailedRemovalIsNothingForTheNextAccount() {
        AppForTests app;
        openDevices(app);
        app.waitFor(u"Remove device named quick badger"_s);
        app.service.failNext(u"RemoveDevice"_s, u"UNAVAILABLE"_s);
        click(app, u"Remove device named quick badger"_s);
        click(app, u"Remove"_s);
        app.waitFor(u"Failed to remove device"_s);
        switchAccount(app);
        QTRY_VERIFY(!app.has(u"Failed to remove device"_s, QAccessible::Dialog));
        QCOMPARE(app.route(), Route::ManageDevices);
    }

    void triesAgainToReadTheDevices() {
        AppForTests app;
        app.service.failNext(u"ListDevices"_s, u"UNAVAILABLE"_s);
        openDevices(app);
        app.waitFor(u"Failed to fetch list of devices"_s);
        click(app, u"Try again"_s);
        app.waitFor(u"Quick Badger, Created: 2026-02-10"_s);
        QVERIFY(!app.has(u"Try again"_s));
    }

    void showsAndHidesTheAccountNumber() {
        AppForTests app;
        openAccount(app);
        QVERIFY(!app.has(shownNumber));
        const auto *eye = app.control(u"Show account number"_s);
        const auto place = eye->mapRectToScene(QRectF({}, eye->size()));
        click(app, u"Show account number"_s);
        QVERIFY(app.has(shownNumber));
        eye = app.control(u"Hide account number"_s);
        QCOMPARE(eye->mapRectToScene(QRectF({}, eye->size())), place);
        click(app, u"Hide account number"_s);
        QVERIFY(!app.has(shownNumber));
    }

    void copiesTheAccountNumber() {
        AppForTests app;
        openAccount(app);
        app.takeAnnouncements();
        click(app, u"Copy account number"_s);
        QCOMPARE(QGuiApplication::clipboard()->text(), number);
        QCOMPARE(app.takeAnnouncements(),
                 QStringList{u"Copied Mullvad account number to clipboard"_s});
        auto *button = app.control(u"Copy account number"_s);
        QCOMPARE(button->property("iconName").toString(), u"check"_s);
        // Only for a moment.
        QTRY_COMPARE(button->property("iconName").toString(), u"content-copy"_s);
    }

    void saysUntilWhenTheAccountIsPaid() {
        AppForTests app;
        openAccount(app);
        app.showScene(u"out-of-time"_s);
        QTRY_VERIFY(!app.items(u"AccountRow"_s).isEmpty());
        const auto row = app.items(u"AccountRow"_s).last();
        const auto texts = [row] {
            QStringList shown;
            for (const auto *text : row->findChildren<QQuickItem *>())
                shown << text->property("text").toString();
            return shown;
        };
        QTRY_VERIFY(texts().contains(u"Out of time"_s));
        app.click(app.items(u"LinkButton"_s).last());
        QTRY_COMPARE(app.route(), Route::Expired);
    }

    void logsOut() {
        AppForTests app;
        openAccount(app);
        app.service.holdNext(u"LogoutAccount"_s);
        click(app, u"Log out"_s);
        QVERIFY(!app.isEnabled(u"Log out"_s));
        QCOMPARE(app.waitForRequest(u"LogoutAccount"_s), u"desktop gui-logout-button"_s);
        app.service.release(u"LogoutAccount"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        QCOMPARE(app.session.navigation.length(), 1);
        QVERIFY(!app.has(u"Account settings"_s));
    }

    void staysWhenLoggingOutFails() {
        AppForTests app;
        openAccount(app);
        app.service.failNext(u"LogoutAccount"_s, u"UNAVAILABLE"_s);
        click(app, u"Log out"_s);
        QTRY_VERIFY(app.isEnabled(u"Log out"_s));
        QCOMPARE(app.route(), Route::Account);
    }

    void readsBothWarningsBeforeDeletingWithTheKeyboard() {
        AppForTests app;
        app.resize({640, 480});
        app.session.navigation.push(Route::DeleteAccount);
        QTRY_COMPARE(app.route(), Route::DeleteAccount);
        QVERIFY(app.has(u"Deleting your account:"_s, QAccessible::Heading));
        QVERIFY(app.has(u"Refunds will not be possible."_s, QAccessible::ListItem));
        QVERIFY(app.has(u"Deleting your account cannot be undone."_s, QAccessible::StaticText));
        const QString agree =
            u"By checking this box I agree to the risks involved with deleting my account"_s;
        QVERIFY(app.has(agree, QAccessible::CheckBox));
        const auto place = [&app](const QString &name) {
            const auto *item = app.control(name);
            return item->mapRectToScene(QRectF({}, item->size()));
        };
        const auto next = place(u"Continue"_s);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), agree);
        app.press(Qt::Key_Space);
        QVERIFY(app.isChecked(agree));
        QCOMPARE(place(u"Continue"_s), next);
        // With a longer agreement the button starts below the fold.
        app.preferences.change([](auto &values) { values.preferredLocale = u"de"_s; });
        const auto weiter = app.catalog.text(translatable("", "Continue"));
        QVERIFY(weiter != u"Continue"_s);
        app.waitFor(weiter);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), weiter);
        QTRY_VERIFY(place(weiter).bottom() <= app.window.height());
        app.preferences.change([](auto &values) { values.preferredLocale = u"system"_s; });
        QTRY_COMPARE(app.focusName(), u"Continue"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::DeleteAccountConfirmation);
        QVERIFY(app.has(u"Warning: This action cannot be undone."_s, QAccessible::StaticText));
        QVERIFY(app.has(u"Account recovery will not be possible."_s, QAccessible::ListItem));
        const auto field = place(digits);
        const auto eye = place(u"Show account number"_s);
        const auto cancel = place(u"Cancel"_s);
        app.press(Qt::Key_Tab);
        QVERIFY(app.control(digits)->hasActiveFocus());
        app.type(number);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Show account number"_s);
        app.press(Qt::Key_Return);
        QCOMPARE(place(u"Hide account number"_s), eye);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Cancel"_s);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"Delete"_s);
        app.service.holdNext(u"DeleteAccount"_s);
        app.press(Qt::Key_Return);
        waitForCall(app.service, u"DeleteAccount"_s);
        QCOMPARE(place(digits), field);
        QCOMPARE(place(u"Cancel"_s), cancel);
        app.service.release(u"DeleteAccount"_s);
        QTRY_COMPARE(app.route(), Route::AccountDeleted);
    }

    void deletesTheAccountAfterItsNumberWasEntered() {
        AppForTests app;
        openConfirmation(app);
        QVERIFY(app.has(u"You will lose your remaining 29 days."_s));
        app.fill(digits, u"1234"_s);
        click(app, u"Delete"_s);
        QVERIFY(app.has(u"Account number must match"_s, QAccessible::EditableText));
        QVERIFY(!app.service.takeCalls().contains(u"DeleteAccount"_s));
        app.fill(u"Account number must match"_s, u"1234 1234 1234"_s);
        QVERIFY(app.has(digits, QAccessible::EditableText));

        app.service.holdNext(u"DeleteAccount"_s);
        click(app, u"Delete"_s);
        // Nobody can leave now, neither with a key nor with a button.
        waitForCall(app.service, u"DeleteAccount"_s);
        app.press(Qt::Key_Escape);
        click(app, u"Cancel"_s);
        click(app, u"Settings"_s);
        QCOMPARE(app.session.navigation.current().route, Route::DeleteAccountConfirmation);
        app.service.release(u"DeleteAccount"_s);
        QTRY_COMPARE(app.route(), Route::AccountDeleted);
        QCOMPARE(app.session.navigation.length(), 1);

        click(app, u"Go to login"_s);
        QTRY_COMPARE(app.route(), Route::Login);
        QCOMPARE(typed(app), QString());
        QTRY_VERIFY(!app.has(savedButton));
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void saysWhyTheAccountWasNotDeleted() {
        AppForTests app;
        openConfirmation(app);
        const auto *button = app.control(u"Delete"_s, QAccessible::Button);
        const auto place = [button] { return button->mapRectToScene(QRectF({}, button->size())); };
        const auto before = place();
        app.service.failNext(u"DeleteAccount"_s, u"UNAVAILABLE"_s);
        app.fill(digits, number);
        click(app, u"Delete"_s);
        app.waitFor(u"Unable to reach API"_s);
        QVERIFY(app.has(u"Unable to reach API"_s, QAccessible::AlertMessage));
        QCOMPARE(place(), before);
        // Another try takes it away.
        app.type(u"1"_s);
        app.fill(digits, u"1"_s);
        QVERIFY(!app.has(u"Unable to reach API"_s));
    }

    void saysWhenTheAccountMayBeDeleted() {
        AppForTests app;
        app.resize({640, 480});
        openConfirmation(app);
        app.service.failNext(u"DeleteAccount"_s, u"DEADLINE_EXCEEDED"_s);
        app.fill(digits, number);
        click(app, u"Delete"_s);
        const QString problem = u"The API did not answer, so the account may already be deleted"_s;
        app.waitFor(problem);
        QVERIFY(!app.control(problem)->property("truncated").toBool());
        // The service finds out later that the account is gone.
        app.showScene(u"removed-device"_s);
        QCOMPARE(app.route(), Route::DeleteAccountConfirmation);
        QVERIFY(app.has(problem));
    }

    // Another program has logged in with it while the answer was on its way.
    void doesNotDeleteTheNextAccount() {
        AppForTests app;
        openConfirmation(app);
        app.service.control(u"answer"_s, {{u"call"_s, u"DeleteAccount"_s},
                                          {u"type"_s, u"Empty"_s},
                                          {u"value"_s, QJsonObject()},
                                          {u"hold"_s, true}});
        app.fill(digits, number);
        click(app, u"Delete"_s);
        waitForCall(app.service, u"DeleteAccount"_s);
        switchAccount(app);
        QTRY_COMPARE(app.control(digits, QAccessible::EditableText)->property("text").toString(),
                     QString());
        app.service.release(u"DeleteAccount"_s);
        // The next answer is here, so that one was too.
        waitFor(app.session.client.getExpiry(number));
        QCOMPARE(app.session.navigation.current().route, Route::DeleteAccountConfirmation);
        // Nothing holds the user back.
        click(app, u"Cancel"_s);
        QTRY_VERIFY(app.route() != Route::DeleteAccountConfirmation);
    }

    void hasNothingToDeleteOnceLoggedOut() {
        AppForTests app;
        openConfirmation(app);
        app.showScene(u"logged-out"_s);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void asksAgainAfterGoingBack() {
        AppForTests app;
        openConfirmation(app);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::DeleteAccount);
        QVERIFY(!app.isChecked(u"By checking this box I agree to the risks involved with "
                               "deleting my account"_s));
        QVERIFY(!app.isEnabled(u"Continue"_s));
    }

    void theKeyboardReachesEverything() {
        AppForTests app(u"logged-out"_s);
        openLogin(app);
        app.type(number);
        QStringList way;
        for (int i = 0; i < 5; ++i) {
            app.press(Qt::Key_Tab);
            way << app.focusName();
        }
        QCOMPARE(way, (QStringList{u"Hide account number"_s, savedButton, forgetButton, u"Log in"_s,
                                   u"Back"_s}));

        app.showScene(u"logged-in"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        openAccount(app);
        QCOMPARE(app.focusName(), u"Account"_s);
        way.clear();
        for (int i = 0; i < 9; ++i) {
            app.press(Qt::Key_Tab);
            way << app.focusName();
        }
        QCOMPARE(way, (QStringList{u"More actions"_s, u"Manage devices"_s, u"Show account number"_s,
                                   u"Copy account number"_s, u"Add time"_s, u"Log out"_s, u"Back"_s,
                                   u"Settings"_s, u"Account settings"_s}));
        // The menu, without the mouse.
        app.control(u"More actions"_s)->forceActiveFocus(Qt::TabFocusReason);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.focusName(), u"Delete account"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::DeleteAccount);
    }

    // Whatever goes wrong.
    void neverWritesAnAccountNumberIntoTheLog() {
        written.clear();
        printMessage = qInstallMessageHandler(
            [](QtMsgType type, const QMessageLogContext &context, const QString &message) {
                written << message;
                printMessage(type, context, message);
            });
        {
            AppForTests app(u"logged-out"_s);
            for (const auto &code : {u"UNAUTHENTICATED"_s, u"UNAVAILABLE"_s, u"INTERNAL"_s}) {
                app.service.failNext(u"LoginAccount"_s, code, u"No account "_s + number);
                app.session.account.logIn(number);
                QTRY_COMPARE(app.session.account.login().phase, account::LoginPhase::Failed);
            }
            app.session.account.logIn(number);
            QTRY_VERIFY(app.session.account.isLoggedIn());
            for (const auto &call : {u"ListDevices"_s, u"RemoveDevice"_s, u"DeleteAccount"_s})
                app.service.failNext(call, u"INTERNAL"_s, u"No account "_s + number);
            waitFor(app.session.account.readDevices());
            app.service.failNext(u"ListDevices"_s, u"INTERNAL"_s, number);
            waitFor(app.session.account.removeDevice(u"1"_s));
            waitFor(app.session.account.deleteAccount(number));
        }
        qInstallMessageHandler(nullptr);
        QVERIFY(written.join(u' ').contains(u"The login failed"));
        QVERIFY(!written.join(u' ').contains(number));
    }
};

QTEST_MAIN(AccountPagesTest)
#include "tst_account-pages.moc"
