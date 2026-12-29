// SPDX-License-Identifier: GPL-3.0-or-later
// The account behind the pages, with the fake service. The cases about its pages are in tst_*-page.cpp.
#include "app-for-tests.h"

#include "account/account-routes.h"

using namespace Qt::StringLiterals;
using namespace krtek;
using account::LoginMethod;
using account::LoginPhase;
using account::LoginProblem;
using account::TimeState;

namespace {

const QString number = u"1234123412341234"_s;

void setExpiry(AppForTests &app, int days) {
    const auto expiry = QDateTime::currentDateTimeUtc().addDays(days).toString(Qt::ISODate);
    app.service.control(u"set"_s, {{u"name"_s, u"expiry"_s}, {u"value"_s, expiry}});
}

} // namespace

class AccountTest : public QObject {
    Q_OBJECT

private slots:
    void logsInAndOut() {
        AppForTests app(u"first-start"_s);
        auto &account = app.session.account;
        app.service.holdNext(u"LoginAccount"_s);
        account.logIn(number);
        QCOMPARE(account.login(), (account::LoginState{.phase = LoginPhase::Working}));
        app.release(u"LoginAccount"_s);
        QTRY_VERIFY(account.isLoggedIn());
        QCOMPARE(account.number(), number);
        QCOMPARE(account.newDevice(), u"happy mole"_s);
        QTRY_VERIFY(account.expiry());
        QTRY_COMPARE(account.savedNumber(), number);

        QVERIFY(waitFor(account.logOut(account::LogoutSource::LogoutButton)));
        QCOMPARE(app.waitForRequest(u"LogoutAccount"_s), u"desktop gui-logout-button"_s);
        QTRY_VERIFY(!account.isLoggedIn());
        QVERIFY(account.number().isEmpty() && !account.expiry() && account.newDevice().isEmpty());
        // It stays for the next login.
        QCOMPARE(account.savedNumber(), number);
    }

    void saysWhyALoginFailed_data() {
        QTest::addColumn<QString>("code");
        QTest::addColumn<LoginProblem>("problem");
        QTest::newRow("invalid") << u"UNAUTHENTICATED"_s << LoginProblem::InvalidAccount;
        QTest::newRow("no contact") << u"UNAVAILABLE"_s << LoginProblem::Communication;
        QTest::newRow("no list") << u"RESOURCE_EXHAUSTED"_s << LoginProblem::DeviceList;
    }

    void saysWhyALoginFailed() {
        QFETCH(const QString, code);
        QFETCH(const LoginProblem, problem);
        AppForTests app(u"logged-out"_s);
        auto &account = app.session.account;
        app.service.failNext(u"LoginAccount"_s, code);
        app.service.failNext(u"ListDevices"_s, u"UNAVAILABLE"_s);
        account.logIn(number);
        QTRY_COMPARE(account.login().phase, LoginPhase::Failed);
        QCOMPARE(account.login().problem, problem);
        account.typeNumber(u"1"_s);
        QCOMPARE(account.login(), account::LoginState());
        QCOMPARE(account.number(), u"1"_s);
    }

    void aLoginThatWasGivenUpDoesNotCount() {
        AppForTests app(u"logged-out"_s);
        auto &account = app.session.account;
        app.service.holdNext(u"LoginAccount"_s, 2);
        account.logIn(u"9999999999999999"_s);
        waitForCall(app.service, u"LoginAccount"_s);
        account.cancelLogin();
        QVERIFY(account.number().isEmpty());
        QCOMPARE(account.login(), account::LoginState());

        // The answer to the first one comes while the second one is on its way.
        bool hasFailed = false;
        connect(&account, &app::Account::changed, this,
                [&] { hasFailed = hasFailed || account.login().phase == LoginPhase::Failed; });
        account.logIn(number);
        app.release(u"LoginAccount"_s);
        QTRY_VERIFY(account.isLoggedIn());
        QVERIFY(!hasFailed);
    }

    void listsTheDevicesWhenThereAreTooMany() {
        AppForTests app(u"too-many-devices"_s);
        auto &account = app.session.account;
        account.logIn(number);
        QTRY_COMPARE(account.login().phase, LoginPhase::TooManyDevices);
        QCOMPARE(account.devices().size(), 5);
        QVERIFY(waitFor(account.removeDevice(account.devices().at(2).id)));
        QTRY_COMPARE(account.devices().size(), 4);

        // It fails, but the device is gone.
        app.service.failNext(u"RemoveDevice"_s, u"UNAVAILABLE"_s);
        QVERIFY(waitFor(account.removeDevice(u"gone"_s)));
        // It fails, and the device is still there.
        app.service.failNext(u"RemoveDevice"_s, u"UNAVAILABLE"_s);
        QVERIFY(!waitFor(account.removeDevice(account.devices().first().id)));
        // It fails, and nobody knows.
        app.service.failNext(u"RemoveDevice"_s, u"UNAVAILABLE"_s);
        app.service.failNext(u"ListDevices"_s, u"UNAVAILABLE"_s);
        QVERIFY(!waitFor(account.removeDevice(u"gone"_s)));

        account.logIn(account.number());
        QTRY_VERIFY(account.isLoggedIn());
    }

    void createsAnAccountWithoutTime() {
        AppForTests app(u"first-start"_s);
        auto &account = app.session.account;
        app.service.failNext(u"CreateNewAccount"_s, u"UNAVAILABLE"_s);
        account.createAccount();
        QTRY_COMPARE(account.login().problem, LoginProblem::CreatingAccount);
        QCOMPARE(account.login().method, LoginMethod::NewAccount);

        app.service.holdNext(u"GetAccountData"_s);
        account.createAccount();
        QTRY_VERIFY(account.login().isNewAccount());
        // Also before that was read.
        QCOMPARE(account.access(), home::Access::OutOfTime);
        app.release(u"GetAccountData"_s);
        QCOMPARE(account.newDevice(), u"happy mole"_s);
        account.setNewDevice(false);
        account.finishSetup();
        QVERIFY(account.isLoggedIn() && !account.login().isNewAccount());
        QCOMPARE(account.newDevice(), u"happy mole"_s);
    }

    void forgetsTheSavedNumber() {
        AppForTests app(u"logged-out"_s);
        auto &account = app.session.account;
        QCOMPARE(account.savedNumber(), number);
        app.service.failNext(u"ClearAccountHistory"_s, u"UNAVAILABLE"_s);
        account.forgetSavedNumber();
        QTRY_COMPARE(account.login().problem, LoginProblem::ForgettingAccount);
        QCOMPARE(account.savedNumber(), number);
        account.forgetSavedNumber();
        QTRY_COMPARE(account.savedNumber(), QString());
    }

    // M-29: Mullvad lets nobody connect whose time is over, so somebody has paid.
    void readsTheTimeAgainWhenMullvadConnectsNevertheless() {
        AppForTests app(u"out-of-time"_s);
        QTRY_COMPARE(app.session.account.access(), home::Access::OutOfTime);
        waitFor(app.session.client.getExpiry(number));
        setExpiry(app, 30);
        app.service.takeCalls();
        waitFor(app.session.client.connectTunnel());
        // What was read a moment ago would be good for ten seconds.
        QTRY_VERIFY(app.session.account.expiry() > QDateTime::currentDateTimeUtc());
        QCOMPARE(app.session.account.access(), home::Access::Ready);
        QCOMPARE(app.service.takeCalls().count(u"GetAccountData"_s), 1);
    }

    void readsTheTimeOnlyWhenItIsOld() {
        QDateTime now = QDateTime::currentDateTimeUtc();
        AppForTests app({.clock = [&now] { return now; }});
        QTRY_VERIFY(app.session.account.expiry());
        app.service.takeCalls();
        app.session.onWindowActive();
        waitForCall(app.service, u"GetVersionInfo"_s);
        QVERIFY(!app.service.takeCalls().contains(u"GetAccountData"_s));
        now = now.addSecs(60);
        app.session.onWindowActive();
        waitForCall(app.service, u"GetAccountData"_s);
    }

    void takesTheTimeOfAVoucher() {
        AppForTests app(u"out-of-time"_s);
        auto &account = app.session.account;
        QTRY_COMPARE(account.timeState(), TimeState::Over);
        const auto wrong = waitFor(account.redeem(u"XXXXXXXXXXXXXXXX"_s));
        QCOMPARE(wrong.error(), account::VoucherError::Invalid);
        const auto voucher = waitFor(account.redeem(u"AAAABBBBCCCCDDDD"_s));
        QCOMPARE(account.timeState(), TimeState::Over);
        account.takeVoucher(voucher.value());
        QCOMPARE(account.timeState(), TimeState::Added);
        QCOMPARE(account.expiry(), voucher.value().newExpiry);
        const auto used = waitFor(account.redeem(u"AAAABBBBCCCCDDDD"_s));
        QCOMPARE(used.error(), account::VoucherError::AlreadyUsed);
    }

    void deletesTheAccount() {
        AppForTests app;
        auto &account = app.session.account;
        app.service.failNext(u"DeleteAccount"_s, u"DEADLINE_EXCEEDED"_s);
        QCOMPARE(waitFor(account.deleteAccount(number)).error(),
                 account::DeletionError::MayBeDeleted);
        QVERIFY(account.isLoggedIn());
        QVERIFY(waitFor(account.deleteAccount(number)).isOk());
        QTRY_VERIFY(!account.isLoggedIn());
        QTRY_COMPARE(account.savedNumber(), QString());
    }

    // The number of a removed device can still be compared, for example to delete the account.
    void keepsTheNumberOfARemovedDevice() {
        AppForTests app;
        app.showScene(u"removed-device"_s);
        QCOMPARE(app.session.account.access(), home::Access::DeviceRemoved);
        QVERIFY(!app.session.account.isLoggedIn());
        QCOMPARE(app.session.account.number(), number);
    }

    void looksAgainWhetherTheUpgradeIsOver() {
        AppForTests app(u"after-upgrade"_s);
        QVERIFY(app.session.service.isPerformingPostUpgrade());
        app.showScene(u"logged-out"_s);
        QTRY_VERIFY(!app.session.service.isPerformingPostUpgrade());
    }

    void showsTheResultOfALoginForAMoment() {
        AppForTests app({.scene = u"logged-out"_s, .loginResultTime = std::chrono::hours(1)});
        app.session.navigation.push(Route::Login);
        app.session.account.logIn(number);
        QTRY_VERIFY(app.session.account.isLoggedIn());
        QTRY_COMPARE(app.route(), Route::Login);
        app.session.accountNavigation.findChild<QTimer *>()->start(0);
        QTRY_COMPARE(app.route(), Route::Main);
        // Nothing of the login is left to go back to.
        QCOMPARE(app.session.navigation.length(), 1);
    }

    // T-E12: it finished while something else was open.
    void leavesTheLoginLater() {
        AppForTests app({.scene = u"logged-out"_s});
        app.session.navigation.push(Route::Login);
        app.service.holdNext(u"LoginAccount"_s);
        app.session.account.logIn(number);
        app.session.navigation.push(Route::Settings);
        app.release(u"LoginAccount"_s);
        QTRY_VERIFY(app.session.account.isLoggedIn());
        QTRY_COMPARE(app.route(), Route::Settings);
        app.session.navigation.pop();
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void leavesThePagesOfAnAccountThatIsGone() {
        AppForTests app;
        app.session.navigation.push(Route::Account);
        app.session.navigation.push(Route::ManageDevices);
        QTRY_COMPARE(app.route(), Route::ManageDevices);
        app.showScene(u"logged-out"_s);
        QTRY_COMPARE(app.route(), Route::Main);

        app.showScene(u"logged-in"_s);
        app.session.navigation.push(Route::Account);
        app.session.navigation.push(Route::Settings);
        app.showScene(u"removed-device"_s);
        QTRY_COMPARE(app.route(), Route::Settings);
        // The account is not there any more to go back to.
        QCOMPARE(app.session.navigation.length(), 2);
        app.session.navigation.pop();
        QTRY_COMPARE(app.route(), Route::Main);
    }
};

QTEST_MAIN(AccountTest)
#include "tst_account.moc"
