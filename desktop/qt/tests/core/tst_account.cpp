// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/account-page.spec.ts, account-number.spec.ts and mullvad-access.spec.ts.
#include "account/account-page.h"
#include "account/account-routes.h"
#include "account/account-texts.h"
#include "account/add-time-page.h"
#include "account/delete-account.h"
#include "account/device-rows.h"
#include "account/login-page.h"
#include "account/voucher-page.h"
#include "date-text.h"

#include <QMetaEnum>
#include <QTest>
#include <QTimeZone>

#include <ctime>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::account;

namespace {

const Catalog catalog;
const QDateTime now(QDate(2026, 12, 25), QTime(12, 0), QTimeZone::UTC);
constexpr qint64 hour = 60 * 60;
constexpr qint64 day = 24 * hour;

const LoginState loggedOut;
const LoginState loggingIn{.phase = LoginPhase::Working};
const LoginState creating{.phase = LoginPhase::Working, .method = LoginMethod::NewAccount};
const LoginState tooManyDevices{.phase = LoginPhase::TooManyDevices};
const LoginState failed{.phase = LoginPhase::Failed};
const LoginState loggedIn{.phase = LoginPhase::LoggedIn};
const LoginState newAccount{.phase = LoginPhase::LoggedIn, .method = LoginMethod::NewAccount};

std::optional<Route> next(Route current, const LoginState &login,
                          TimeState time = TimeState::Normal, const LoginState &before = {}) {
    return nextAccountRoute(current, login, time, before);
}

LoginState failedBy(LoginProblem problem, LoginMethod method = LoginMethod::ExistingAccount) {
    return {.phase = LoginPhase::Failed, .method = method, .problem = problem};
}

LoginPage page(const LoginState &login, const QString &typed = {}, const QString &saved = {}) {
    return loginPage({.login = login, .typedNumber = typed, .savedNumber = saved}, catalog);
}

} // namespace

class AccountTest : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() {
        qputenv("TZ", "UTC");
        tzset();
    }

    void knowsAccountNumbers() {
        for (const auto &text : {u"1234567890123456"_s, u"123456789012"_s, u"1234567890"_s})
            QVERIFY(looksLikeAccountNumber(text));
        for (const auto &text : {u"12345678901234567"_s, u"123456789012345a"_s, u"12345678901e"_s,
                                 u"123456789"_s, u"1234567890\n"_s, u"١٢٣٤٥٦٧٨٩٠"_s})
            QVERIFY(!looksLikeAccountNumber(text));
    }

    void showsOnlyTheLastDigitsOfASavedNumber() {
        QCOMPARE(maskedNumber(u"1234567890124821"_s), u"•••• •••• •••• 4821"_s);
        QCOMPARE(maskedNumber(u"1234 5678 9012 4821"_s), u"•••• •••• •••• 4821"_s);
        QCOMPARE(maskedNumber(u"1234567890"_s), u"•••• ••78 90"_s);
        QCOMPARE(maskedNumber(u"123"_s), u"123"_s);
        QCOMPARE(numberText(u"1234567890124821"_s), u"1234 5678 9012 4821"_s);
    }

    void saysUntilWhenTheAccountIsPaid() {
        QCOMPARE(paidUntil(now.addSecs(day), now, catalog),
                 (PaidUntil{.text = u"Dec 26, 2026, 12:00\u00a0PM"_s}));
        QCOMPARE(paidUntil(now.addSecs(-day), now, catalog),
                 (PaidUntil{.text = u"Out of time"_s, .isOver = true}));
        QCOMPARE(paidUntil({}, now, catalog), (PaidUntil{.text = u"Currently unavailable"_s}));
    }

    // What Chromium writes for the same moment.
    void writesDatesAsABrowserDoes_data() {
        QTest::addColumn<QString>("expected");
        QTest::newRow("en") << u"Mar 5, 2027, 4:07 AM"_s;
        QTest::newRow("da") << u"5. mar. 2027, 04.07"_s;
        QTest::newRow("de") << u"05.03.2027, 04:07"_s;
        QTest::newRow("es") << u"5 mar 2027, 4:07"_s;
        QTest::newRow("fi") << u"5.3.2027 klo 4.07"_s;
        QTest::newRow("fr") << u"5 mars 2027, 04:07"_s;
        QTest::newRow("it") << u"5 mar 2027, 04:07"_s;
        QTest::newRow("ja") << u"2027/03/05 4:07"_s;
        QTest::newRow("ko") << u"2027. 3. 5. 오전 4:07"_s;
        QTest::newRow("nb") << u"5. mars 2027, 04:07"_s;
        QTest::newRow("nl") << u"5 mrt 2027, 04:07"_s;
        QTest::newRow("pl") << u"5 mar 2027, 04:07"_s;
        QTest::newRow("pt") << u"5 de mar. de 2027, 04:07"_s;
        QTest::newRow("ru") << u"5 мар. 2027 г., 04:07"_s;
        QTest::newRow("sv") << u"5 mars 2027 04:07"_s;
        QTest::newRow("th") << u"5 มี.ค. 2570 04:07"_s;
        QTest::newRow("tr") << u"5 Mar 2027 04:07"_s;
        QTest::newRow("uk") << u"5 бер. 2027 р., 04:07"_s;
        QTest::newRow("zh-CN") << u"2027年3月5日 04:07"_s;
    }

    void writesDatesAsABrowserDoes() {
        QFETCH(const QString, expected);
        Catalog other;
        other.setLanguage(QString::fromLatin1(QTest::currentDataTag()));
        const QDateTime moment(QDate(2027, 3, 5), QTime(4, 7), QTimeZone::UTC);
        QCOMPARE(dateText(moment, other).replace(QChar::Nbsp, u' '), expected);
    }

    // The year 2571 has none in the calendar that everybody else uses.
    void writesALeapDayInThai() {
        Catalog thai;
        thai.setLanguage(u"th"_s);
        const QDateTime moment(QDate(2028, 2, 29), QTime(4, 7), QTimeZone::UTC);
        QCOMPARE(dateText(moment, thai), u"29 \u0e01.\u0e1e. 2571 04:07"_s);
    }

    void acceptsOnlyTheNumberOfTheAccount() {
        const QString number = u"1234123412341234"_s;
        QVERIFY(!numberProblem(number, number));
        QVERIFY(!numberProblem(u"1234 1234-1234 1234"_s, number));
        QCOMPARE(numberProblem(u"123412341234123"_s, number), DeletionProblem::NumberDiffers);
        QCOMPARE(numberProblem({}, number), DeletionProblem::NumberDiffers);
        // It never matches a number that is not known.
        QCOMPARE(numberProblem({}, {}), DeletionProblem::NumberUnknown);
    }

    void saysWhyTheAccountWasNotDeleted() {
        const auto text = [](DeletionError error) {
            return deletionProblemText(deletionProblem(error), catalog);
        };
        QCOMPARE(text(DeletionError::NumberDiffers), u"Account number must match"_s);
        QCOMPARE(text(DeletionError::Unreachable), u"Unable to reach API"_s);
        // Nobody may think that nothing has happened.
        QVERIFY(text(DeletionError::MayBeDeleted).contains(u"may already be deleted"));
        QCOMPARE(text(DeletionError::Failed),
                 u"Failed to delete account, please contact Mullvad's support"_s);
        QCOMPARE(deletionProblemText(DeletionProblem::NumberUnknown, catalog),
                 u"Unable to verify account number, please contact Mullvad's support"_s);
    }

    void explainsWhatDeletingMeans() {
        const auto warning = deletionWarning(catalog);
        QCOMPARE(warning.title, u"Warning: This action cannot be undone."_s);
        QCOMPARE(warning.consequences,
                 (QStringList{u"You will lose access to this account on all devices."_s,
                              u"Account recovery will not be possible."_s}));
        const auto footer = deletionProblems(catalog);
        QVERIFY(!footer.contains(deletionProblemText(DeletionProblem::NumberDiffers, catalog)));
        for (const auto problem : {DeletionProblem::NumberUnknown, DeletionProblem::Unreachable,
                                   DeletionProblem::MayBeDeleted, DeletionProblem::Failed})
            QVERIFY(footer.contains(deletionProblemText(problem, catalog)));
        QCOMPARE(farewellText(catalog),
                 u"Thanks for being part of Mullvad's community.\nPrivacy is for the people!"_s);
    }

    void putsTheAccountOnItsPage() {
        QCOMPARE(accountPage({.deviceName = u"happy mole"_s,
                              .accountNumber = u"1234123412341234"_s,
                              .expiry = now.addDays(-1),
                              .now = now},
                             catalog),
                 (AccountPage{.deviceName = u"Happy Mole"_s,
                              .number = u"1234 1234 1234 1234"_s,
                              .hiddenNumber = u"•••• •••• •••• ••••"_s,
                              .paidUntil = u"Out of time"_s,
                              .isOver = true}));
    }

    void warnsAboutTheTimeThatGetsLost() {
        const auto text = [](qint64 seconds) {
            return lostTimeText(now.addSecs(seconds), now, catalog);
        };
        QCOMPARE(text(289 * day + hour), u"You will lose your remaining 289 days."_s);
        QCOMPARE(text(day + hour), u"You will lose your remaining day."_s);
        QCOMPARE(text(hour), u"You will lose your remaining time."_s);
        QCOMPARE(text(-hour), QString());
        QCOMPARE(lostTimeText({}, now, catalog), u"Could not display remaining days."_s);
    }

    void saysHowMuchTimeWasAdded() {
        const QDateTime until(QDate(2027, 2, 26), QTime(12, 0), QTimeZone::UTC);
        QCOMPARE(timeAddedText(until, 30 * day, catalog).simplified(),
                 u"30 days was added, account paid until Feb 26, 2027, 12:00 PM."_s);
        QCOMPARE(timeAddedText(until, 366 * day, catalog).section(u' ', 0, 3),
                 u"1 year was added,"_s);
        QCOMPARE(timeAddedText(until, {}, catalog).simplified(),
                 u"Account paid until Feb 26, 2027, 12:00 PM."_s);
    }

    void onlyAnotherDateMeansThatSomebodyHasPaid() {
        const auto over = timeAfter({}, now.addDays(-1), now);
        QCOMPARE(over.state, TimeState::Over);
        // The clock has moved back to before the end.
        QCOMPARE(timeAfter(over, over.expiry, now.addDays(-2)).state, TimeState::Normal);
        const auto added = timeAfter(over, now.addDays(30), now);
        QCOMPARE(added.state, TimeState::Added);
        QCOMPARE(timeAfter(added, added.expiry, now).state, TimeState::Normal);
        QCOMPARE(timeAfter(timeAfter({}, now.addDays(1), now), now.addDays(30), now).state,
                 TimeState::Normal);
        // While it is read again, it isn't known, but nobody forgets that it was over.
        const auto unknown = timeAfter(over, {}, now);
        QVERIFY(!unknown.expiry);
        QCOMPARE(unknown.state, TimeState::Normal);
        QCOMPARE(timeAfter(unknown, now.addDays(30), now).state, TimeState::Added);
        QCOMPARE(timeAfter(timeAfter(unknown, {}, now), now.addDays(30), now).state,
                 TimeState::Added);
        QCOMPARE(timeAfter(unknown, over.expiry, now.addDays(-2)).state, TimeState::Normal);
        QCOMPARE(timeAfter(timeAfter({}, {}, now), now.addDays(30), now).state, TimeState::Normal);
    }

    void theServiceDecidesWhoIsLoggedIn() {
        QCOMPARE(loginAfterDevice(loggingIn, Login::LoggedIn, true), loggedIn);
        QCOMPARE(loginAfterDevice(creating, Login::LoggedIn, true), newAccount);
        QCOMPARE(loginAfterDevice(tooManyDevices, Login::LoggedIn, true), loggedIn);
        // It tells it again after each connect.
        QCOMPARE(loginAfterDevice(newAccount, Login::LoggedIn, true), newAccount);
        // Another program has logged in with an account that is not new.
        QCOMPARE(loginAfterDevice(newAccount, Login::LoggedIn, false), loggedIn);
        for (const auto login : {Login::LoggedOut, Login::Revoked, Login::Unknown})
            QCOMPARE(loginAfterDevice(newAccount, login, true), loggedOut);
    }

    void neverLeavesAPageThatIsNotAboutTheAccount() {
        const auto routes = QMetaEnum::fromType<Route>();
        int others = 0;
        for (int i = 0; i < routes.keyCount(); ++i) {
            const auto route = Route(routes.value(i));
            if (isAccountRoute(route) || loginRoutes.contains(route))
                continue;
            ++others;
            for (const auto &login :
                 {loggedOut, loggingIn, tooManyDevices, failed, loggedIn, newAccount}) {
                for (const auto time : {TimeState::Normal, TimeState::Over, TimeState::Added})
                    QVERIFY(!next(route, login, time));
            }
        }
        QCOMPARE(others, routes.keyCount() - 10);
    }

    void goesOnAfterLoggingIn() {
        QCOMPARE(next(Route::Login, loggedIn), Route::Main);
        QCOMPARE(next(Route::TooManyDevices, loggedIn), Route::Main);
        QCOMPARE(next(Route::Login, loggedIn, TimeState::Over), Route::Main);
        QCOMPARE(next(Route::Login, newAccount), Route::Expired);
        // The user went back while the account was created.
        QCOMPARE(next(Route::Main, newAccount, TimeState::Over, creating), Route::Expired);
        QVERIFY(!next(Route::Main, newAccount, TimeState::Over, newAccount));
        QVERIFY(!next(Route::Main, loggedIn, TimeState::Normal, loggingIn));
        QVERIFY(!next(Route::Settings, newAccount, TimeState::Over, creating));
    }

    void staysOnLoginUntilThereIsAResult() {
        for (const auto &login : {loggedOut, loggingIn, creating, failed})
            QVERIFY(!next(Route::Login, login));
        QCOMPARE(next(Route::Login, tooManyDevices), Route::TooManyDevices);
        QVERIFY(!next(Route::TooManyDevices, tooManyDevices));
        QCOMPARE(next(Route::TooManyDevices, loggedOut), Route::Login);
    }

    void confirmsAddedTimeOnlyWhereItIsAdded() {
        for (const auto route : addTimeRoutes) {
            QCOMPARE(next(route, loggedIn, TimeState::Added), Route::TimeAdded);
            QVERIFY(!next(route, loggedIn));
            QVERIFY(!next(route, loggedIn, TimeState::Over));
        }
        QVERIFY(!next(Route::Account, loggedIn, TimeState::Added));
    }

    void closesThePagesOfAnAccountThatIsGone() {
        for (const auto route : {Route::Account, Route::DeleteAccount, Route::ManageDevices,
                                 Route::Expired, Route::RedeemVoucher, Route::VoucherSuccess,
                                 Route::TimeAdded, Route::SetupFinished}) {
            QCOMPARE(next(route, loggedOut), Route::Main);
            QCOMPARE(accountRedirect(route, loggedOut, TimeState::Over), Route::Main);
            QVERIFY(!accountRedirect(route, loggedIn, TimeState::Over));
            QVERIFY(!accountRedirect(route, newAccount, TimeState::Over));
        }
        for (const auto route : addTimeRoutes) {
            for (const auto time : {TimeState::Normal, TimeState::Added}) {
                QCOMPARE(accountRedirect(route, newAccount, time), Route::TimeAdded);
                // Anybody else may want to add more.
                QVERIFY(!accountRedirect(route, loggedIn, time));
            }
        }
        QVERIFY(isForgottenWithAccount(Route::Account));
        QVERIFY(isForgottenWithAccount(Route::DeleteAccountConfirmation));
        QVERIFY(!isForgottenWithAccount(Route::Settings));
        QVERIFY(!accountRedirect(Route::Login, loggedOut, TimeState::Over));
        QCOMPARE(accountRedirect(Route::Login, loggedIn, TimeState::Over), Route::Main);
        QCOMPARE(accountRedirect(Route::Login, newAccount, TimeState::Over), Route::Expired);
    }

    void saysHowTheLoginGoes_data() {
        QTest::addColumn<LoginState>("login");
        QTest::addColumn<QStringList>("texts");
        const auto row = [](const char *name, const LoginState &login, const QString &title,
                            const QString &status) {
            QTest::newRow(name) << login << QStringList{title, status};
        };
        row("nothing", loggedOut, u"Log in"_s, {});
        row("login", loggingIn, u"Logging in..."_s, u"Checking account number"_s);
        row("creating", creating, u"Creating account..."_s, u"Please wait"_s);
        row("devices", tooManyDevices, u"Logging in..."_s, u"Too many devices"_s);
        row("logged in", loggedIn, u"Logged in"_s, u"Valid account number"_s);
        row("created", newAccount, u"Account created"_s, u"Logged in"_s);
        row("invalid", failedBy(LoginProblem::InvalidAccount), u"Login failed"_s,
            u"Invalid account number"_s);
        row("no contact", failedBy(LoginProblem::Communication), u"Login failed"_s,
            u"Unable to reach API"_s);
        row("no list", failedBy(LoginProblem::DeviceList), u"Login failed"_s,
            u"Failed to fetch list of devices"_s);
        row("not created", failedBy(LoginProblem::CreatingAccount, LoginMethod::NewAccount),
            u"Error"_s, u"Failed to create account"_s);
        row("not forgotten", failedBy(LoginProblem::ForgettingAccount), u"Log in"_s,
            u"Unknown error"_s);
    }

    void saysHowTheLoginGoes() {
        QFETCH(const LoginState, login);
        QFETCH(const QStringList, texts);
        const auto shown = page(login);
        QCOMPARE((QStringList{shown.title, shown.status}), texts);
        QCOMPARE(shown.isWaiting, login.phase == LoginPhase::Working);
        QCOMPARE(shown.hasFailed, login.phase == LoginPhase::Failed);
        QCOMPARE(shown.canType,
                 login.phase == LoginPhase::LoggedOut || login.phase == LoginPhase::Failed);
    }

    void waitsForTheEndOfTheUpgrade() {
        const auto shown =
            loginPage({.isUpgrading = true, .typedNumber = u"1234123412341234"_s}, catalog);
        QCOMPARE(shown.title, u"Upgrading..."_s);
        QCOMPARE(shown.status, u"Finishing upgrade."_s);
        QVERIFY(shown.isWaiting && !shown.canType && !shown.canLogIn && !shown.canCreate);
    }

    void needsTenDigitsToLogIn() {
        QVERIFY(!page(loggedOut, u"123456789"_s).canLogIn);
        QVERIFY(page(loggedOut, u"1234567890"_s).canLogIn);
        QVERIFY(!page(loggingIn, u"1234567890"_s).canLogIn);
        QVERIFY(page(loggedOut).canCreate);
        QVERIFY(!page(loggedOut, u"1"_s).canCreate);
        QVERIFY(page(failed).isNumberWrong);
        QVERIFY(
            !page(failedBy(LoginProblem::CreatingAccount, LoginMethod::NewAccount)).isNumberWrong);
    }

    void keepsThePlaceOfTheSavedAccountWhileLoggingIn() {
        const QString saved = u"1234567890124821"_s;
        const auto shown = page(loggedOut, {}, saved);
        QVERIFY(shown.hasPlaceForSaved);
        QCOMPARE(shown.savedNumber, u"•••• •••• •••• 4821"_s);
        QCOMPARE(shown.savedName, u"Login with account number 1234 5678 9012 4821"_s);
        QCOMPARE(shown.forgetName, u"Forget account number 1234 5678 9012 4821"_s);
        QVERIFY(!page(loggedOut).hasPlaceForSaved);
        // The number of a new login is saved at once, and the old one can be gone.
        QVERIFY(!page(loggingIn, {}, saved).hasPlaceForSaved);
        QVERIFY(page(loggingIn, {}, saved).savedNumber.isEmpty());
        const auto gone = loginPage({.login = creating, .hadPlaceForSaved = true}, catalog);
        QVERIFY(gone.hasPlaceForSaved && gone.savedNumber.isEmpty());
    }

    void listsTheDeviceInUseFirst() {
        const QDateTime created(QDate(2026, 2, 10), QTime(23, 59), QTimeZone::UTC);
        const QList<Device> devices{{u"1"_s, u"quick badger"_s, created},
                                    {u"2"_s, u"happy mole"_s, created},
                                    {u"3"_s, u"calm heron"_s, created}};
        const auto rows = deviceRows(devices, u"happy mole"_s, {u"3"_s}, catalog);
        QCOMPARE(rows.size(), 3);
        QCOMPARE(rows.at(0).name, u"Happy Mole"_s);
        QVERIFY(rows.at(0).isCurrent && !rows.at(1).isCurrent);
        QCOMPARE(rows.at(1).created, u"Created: 2026-02-10"_s);
        QCOMPARE(rows.at(1).removeName, u"Remove device named quick badger"_s);
        QVERIFY(!rows.at(1).isRemoving && rows.at(2).isRemoving);
        QVERIFY(!deviceRows(devices, {}, {}, catalog).at(0).isCurrent);
        QCOMPARE(removeQuestion(u"calm <b>heron"_s, catalog),
                 u"Remove <font color=\"#f5efe6\"><b>Calm &lt;b&gt;heron?</b></font>"_s);
    }

    void knowsWhenNoPageCanOpen() {
        using tunnel::Phase;
        QVERIFY(isInternetBlocked({.phase = Phase::Connecting}));
        QVERIFY(isInternetBlocked({.phase = Phase::Disconnecting}));
        QVERIFY(isInternetBlocked({.phase = Phase::Error}));
        QVERIFY(isInternetBlocked({.phase = Phase::Disconnected, .lockedDown = true}));
        QVERIFY(!isInternetBlocked({.phase = Phase::Disconnected}));
        QVERIFY(!isInternetBlocked({.phase = Phase::Connected}));
        QVERIFY(!isInternetBlocked(
            {.phase = Phase::Error, .error = {.blockingError = tunnel::FirewallError()}}));
    }

    void offersWhatWorksToAddTime() {
        const auto open = addTimePage({.login = loggedIn}, catalog);
        QCOMPARE(open.title, u"Add time"_s);
        QCOMPARE(open.message, u"Either buy credit on Mullvad's website or redeem a voucher."_s);
        QCOMPARE(open.buyText, u"Buy more credit"_s);
        QVERIFY(open.canBuy && !open.isLockedDown && !open.hasDisconnect);

        const auto blocked =
            addTimePage({.login = loggedIn, .time = TimeState::Over, .isBlocked = true}, catalog);
        QCOMPARE(blocked.title, u"Out of time"_s);
        QCOMPARE(blocked.message,
                 u"You have no more VPN time left on this account. To add more, you "
                 "will need to disconnect and access the Internet with an "
                 "unsecure connection."_s);
        QVERIFY(!blocked.canBuy && blocked.hasDisconnect);

        const auto lockedDown =
            addTimePage({.login = loggedIn, .isBlocked = true, .lockdownMode = true}, catalog);
        QVERIFY(lockedDown.canBuy && lockedDown.isLockedDown && !lockedDown.hasDisconnect);
        // Lockdown mode is on, but nothing is blocked right now.
        QVERIFY(!addTimePage({.login = loggedIn, .lockdownMode = true}, catalog).isLockedDown);
    }

    void showsTheNumberOfANewAccount() {
        const auto shown = addTimePage({.login = newAccount,
                                        .time = TimeState::Over,
                                        .accountNumber = u"4321432143214321"_s,
                                        .deviceName = u"happy mole"_s},
                                       catalog);
        QCOMPARE(shown.title, u"Congrats!"_s);
        QCOMPARE(shown.accountNumber, u"4321 4321 4321 4321"_s);
        QCOMPARE(shown.deviceName, u"Device name: Happy Mole"_s);
        QCOMPARE(shown.buyText, u"Buy credit"_s);
        QCOMPARE(shown.message,
                 u"To start using the app, you first need to add time to your "
                 "account. Either buy credit on Mullvad's website or redeem a voucher."_s);
        // Nobody else gets to see a number.
        QVERIFY(addTimePage({.login = loggedIn, .accountNumber = u"1"_s}, catalog)
                    .accountNumber.isEmpty());
    }

    void saysWhatIsWrongWithAVoucher() {
        const QString code = u"AAAABBBBCCCCDDDD"_s;
        QVERIFY(!voucherPage({.typedCode = code.chopped(1)}, catalog).canSend);
        QVERIFY(voucherPage({.typedCode = code}, catalog).canSend);
        const auto sending = voucherPage(
            {.typedCode = code, .isSending = true, .problem = VoucherError::Failed}, catalog);
        QVERIFY(sending.isSending && !sending.canSend);
        QCOMPARE(sending.status, u"Verifying voucher..."_s);
        const auto status = [&](VoucherError problem, const QString &sent) {
            return voucherPage({.typedCode = code, .sentCode = sent, .problem = problem}, catalog);
        };
        QCOMPARE(status(VoucherError::Invalid, code).status, u"Voucher code is invalid."_s);
        QVERIFY(status(VoucherError::Invalid, code).hint.isEmpty());
        QVERIFY(status(VoucherError::Invalid, u"1234123412341234"_s)
                    .hint.startsWith(u"It looks like you’ve entered an account number"));
        QCOMPARE(status(VoucherError::AlreadyUsed, u"1234123412341234"_s).hint, QString());
        QCOMPARE(status(VoucherError::AlreadyUsed, code).status,
                 u"Voucher code has already been used."_s);
        QCOMPARE(status(VoucherError::Failed, code).status, u"An error occurred."_s);
    }
};

QTEST_GUILESS_MAIN(AccountTest)
#include "tst_account.moc"
