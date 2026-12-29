// SPDX-License-Identifier: GPL-3.0-or-later
#include "account-pictures.h"

#include <QTimeZone>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

using App = AppForTests;

const QString number = u"1234123412341234"_s;
const QString wrongNumber = u"9999999999999999"_s;
const QString voucher = u"AAAABBBBCCCCDDDD"_s;
const QString digits = u"Enter account number digits"_s;

void fail(App &app, const QString &call, const QString &code) {
    app.service.control(u"fail"_s, {{u"call"_s, call}, {u"code"_s, code}, {u"times"_s, 9}});
}

void hold(App &app, const QString &call) {
    app.service.holdNext(call, 5);
}

void press(App &app, const QString &name) {
    app.waitFor(name);
    app.click(name, QAccessible::Button);
    QTest::qWait(100);
}

void openLogin(App &app) {
    press(app, u"Log in"_s);
    app.waitFor(u"Account number"_s);
}

void logIn(App &app, const QString &with = number) {
    openLogin(app);
    app.fill(u"Account number"_s, with);
    app.press(Qt::Key_Return);
}

void createAccount(App &app) {
    openLogin(app);
    press(app, u"Create new account"_s);
}

void openDevices(App &app) {
    logIn(app);
    app.waitFor(u"Continue with login"_s);
}

void removeDevice(App &app) {
    press(app, u"Remove device named calm heron"_s);
    press(app, u"Remove"_s);
}

void openAccount(App &app) {
    press(app, u"Account settings"_s);
    app.waitFor(u"More actions"_s);
}

void manageDevices(App &app) {
    press(app, u"Manage devices"_s);
}

void openDeletion(App &app) {
    openAccount(app);
    press(app, u"More actions"_s);
    app.click(u"Delete account"_s, QAccessible::MenuItem);
    app.waitFor(u"Continue"_s);
}

void openConfirmation(App &app) {
    openDeletion(app);
    app.click(app.items(u"Checkbox"_s).first());
    press(app, u"Continue"_s);
    app.waitFor(u"Delete"_s);
}

void deleteWith(App &app, const QString &typed) {
    openConfirmation(app);
    app.fill(digits, typed);
    press(app, u"Delete"_s);
}

void openAddTime(App &app) {
    openAccount(app);
    const auto links = app.items(u"LinkButton"_s);
    app.click(links.last());
    app.waitFor(u"Redeem voucher"_s);
}

void openVoucher(App &app) {
    openAddTime(app);
    press(app, u"Redeem voucher"_s);
    app.waitFor(u"Redeem"_s);
}

void redeem(App &app, const QString &code) {
    openVoucher(app);
    app.fill(u"Enter voucher code"_s, code);
    press(app, u"Redeem"_s);
}

void showNewAccount(App &app) {
    createAccount(app);
    // The result of the login stays, so that it can be in a picture. Here it doesn't.
    QTRY_VERIFY(app.session.account.isLoggedIn());
    app.session.accountNavigation.findChild<QTimer *>()->start(0);
    app.waitFor(u"Redeem voucher"_s);
}

} // namespace

const QList<AccountPicture> &accountPictures() {
    static const QList<AccountPicture> all{
        {u"S05_first"_s, u"first-start"_s, openLogin},
        {u"S05_saved-account"_s, u"logged-out"_s, openLogin},
        {u"S05_filled"_s, u"logged-out"_s,
         [](App &app) {
             openLogin(app);
             app.fill(u"Account number"_s, number);
         }},
        {u"S05_hidden"_s, u"logged-out"_s,
         [](App &app) {
             openLogin(app);
             app.fill(u"Account number"_s, number);
             press(app, u"Hide account number"_s);
         }},
        {u"S05_waiting"_s, u"logged-out"_s,
         [](App &app) {
             hold(app, u"LoginAccount"_s);
             logIn(app);
         }},
        {u"S05_logged-in"_s, u"logged-out"_s,
         [](App &app) {
             logIn(app);
             app.waitFor(u"Logged in"_s);
         }},
        {u"S05_invalid"_s, u"first-start"_s, [](App &app) { logIn(app, wrongNumber); }},
        {u"S05_failed-no-contact"_s, u"logged-out"_s,
         [](App &app) {
             fail(app, u"LoginAccount"_s, u"UNAVAILABLE"_s);
             logIn(app);
         }},
        {u"S05_failed-device-list"_s, u"logged-out"_s,
         [](App &app) {
             fail(app, u"LoginAccount"_s, u"RESOURCE_EXHAUSTED"_s);
             fail(app, u"ListDevices"_s, u"UNAVAILABLE"_s);
             logIn(app);
         }},
        {u"S05_creating"_s, u"first-start"_s,
         [](App &app) {
             hold(app, u"CreateNewAccount"_s);
             createAccount(app);
         }},
        {u"S05_creating-failed"_s, u"first-start"_s,
         [](App &app) {
             fail(app, u"CreateNewAccount"_s, u"UNAVAILABLE"_s);
             createAccount(app);
         }},
        {u"S05_account-created"_s, u"first-start"_s, createAccount},
        {u"S05_question-create"_s, u"logged-out"_s, createAccount},
        {u"S05_question-forget"_s, u"logged-out"_s,
         [](App &app) {
             openLogin(app);
             press(app, u"Forget account number 1234 1234 1234 1234"_s);
         }},
        {u"S05_forgetting-failed"_s, u"logged-out"_s,
         [](App &app) {
             fail(app, u"ClearAccountHistory"_s, u"UNAVAILABLE"_s);
             openLogin(app);
             press(app, u"Forget account number 1234 1234 1234 1234"_s);
             press(app, u"Remove"_s);
         }},
        {u"S05_upgrading"_s, u"after-upgrade"_s, openLogin},
        {u"S06_five"_s, u"too-many-devices"_s, openDevices},
        {u"S06_question-remove"_s, u"too-many-devices"_s,
         [](App &app) {
             openDevices(app);
             press(app, u"Remove device named calm heron"_s);
         }},
        {u"S06_removing"_s, u"too-many-devices"_s,
         [](App &app) {
             openDevices(app);
             hold(app, u"RemoveDevice"_s);
             removeDevice(app);
         }},
        {u"S06_room-again"_s, u"too-many-devices"_s,
         [](App &app) {
             openDevices(app);
             removeDevice(app);
         }},
        {u"S06_remove-failed"_s, u"too-many-devices"_s,
         [](App &app) {
             openDevices(app);
             fail(app, u"RemoveDevice"_s, u"UNAVAILABLE"_s);
             removeDevice(app);
         }},
        {u"S07_default"_s, u"logged-in"_s, openAccount},
        {u"S07_number-shown"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             press(app, u"Show account number"_s);
         }},
        {u"S07_copied"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             press(app, u"Copy account number"_s);
         }},
        {u"S07_long-name"_s, u"long-names"_s, openAccount},
        {u"S07_out-of-time"_s, u"out-of-time"_s, openAccount},
        {u"S07_time-unknown"_s, u"logged-in"_s,
         [](App &app) {
             fail(app, u"GetAccountData"_s, u"UNAVAILABLE"_s);
             app.session.account.readTimeAgain();
             openAccount(app);
         }},
        {u"S07_menu"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             press(app, u"More actions"_s);
         }},
        {u"S07_logging-out"_s, u"logged-in"_s,
         [](App &app) {
             hold(app, u"LogoutAccount"_s);
             openAccount(app);
             press(app, u"Log out"_s);
         }},
        {u"S08_list"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             manageDevices(app);
         }},
        {u"S08_loading"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             hold(app, u"ListDevices"_s);
             manageDevices(app);
         }},
        {u"S08_failed"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             fail(app, u"ListDevices"_s, u"UNAVAILABLE"_s);
             manageDevices(app);
         }},
        {u"S08_question-remove"_s, u"logged-in"_s,
         [](App &app) {
             openAccount(app);
             manageDevices(app);
             press(app, u"Remove device named quick badger"_s);
         }},
        {u"S09_empty"_s, u"logged-in"_s, openDeletion},
        {u"S09_agreed"_s, u"logged-in"_s,
         [](App &app) {
             openDeletion(app);
             app.click(app.items(u"Checkbox"_s).first());
         }},
        {u"S10_empty"_s, u"logged-in"_s, openConfirmation},
        {u"S10_out-of-time"_s, u"out-of-time"_s, openConfirmation},
        {u"S10_filled"_s, u"logged-in"_s,
         [](App &app) {
             openConfirmation(app);
             app.fill(digits, number);
         }},
        {u"S10_shown"_s, u"logged-in"_s,
         [](App &app) {
             openConfirmation(app);
             app.fill(digits, number);
             press(app, u"Show account number"_s);
         }},
        {u"S10_wrong-number"_s, u"logged-in"_s, [](App &app) { deleteWith(app, wrongNumber); }},
        {u"S10_deleting"_s, u"logged-in"_s,
         [](App &app) {
             hold(app, u"DeleteAccount"_s);
             deleteWith(app, number);
         }},
        {u"S10_failed"_s, u"logged-in"_s,
         [](App &app) {
             fail(app, u"DeleteAccount"_s, u"INTERNAL"_s);
             deleteWith(app, number);
         }},
        {u"S10_no-contact"_s, u"logged-in"_s,
         [](App &app) {
             fail(app, u"DeleteAccount"_s, u"UNAVAILABLE"_s);
             deleteWith(app, number);
         }},
        {u"S10_no-answer"_s, u"logged-in"_s,
         [](App &app) {
             fail(app, u"DeleteAccount"_s, u"DEADLINE_EXCEEDED"_s);
             deleteWith(app, number);
         }},
        {u"S11_deleted"_s, u"logged-in"_s,
         [](App &app) {
             deleteWith(app, number);
             app.waitFor(u"Go to login"_s);
         }},
        {u"S12_add-time"_s, u"logged-in"_s, openAddTime},
        {u"S12_out-of-time"_s, u"out-of-time"_s, openAddTime},
        {u"S12_blocked"_s, u"out-of-time-blocked"_s, openAddTime},
        {u"S12_locked-down-question"_s, u"out-of-time"_s,
         [](App &app) {
             app.service.control(u"change_settings"_s,
                                 {{u"value"_s, QJsonObject{{u"lockdown_mode"_s, true}}}});
             const QJsonObject disconnected{{u"locked_down"_s, true}};
             const QJsonObject state{{u"disconnected"_s, disconnected}};
             app.service.control(u"event"_s,
                                 {{u"value"_s, QJsonObject{{u"tunnel_state"_s, state}}}});
             openAddTime(app);
             press(app, u"Buy more credit"_s);
         }},
        {u"S12_new-account"_s, u"first-start"_s, showNewAccount},
        {u"S12_new-account-device-info"_s, u"first-start"_s,
         [](App &app) {
             showNewAccount(app);
             press(app, u"More information"_s);
         }},
        {u"S13_empty"_s, u"out-of-time"_s, openVoucher},
        {u"S13_filled"_s, u"out-of-time"_s,
         [](App &app) {
             openVoucher(app);
             app.fill(u"Enter voucher code"_s, voucher);
         }},
        {u"S13_sending"_s, u"out-of-time"_s,
         [](App &app) {
             hold(app, u"SubmitVoucher"_s);
             redeem(app, voucher);
         }},
        {u"S13_invalid"_s, u"out-of-time"_s, [](App &app) { redeem(app, u"XXXXXXXXXXXXXXXX"_s); }},
        {u"S13_account-number"_s, u"out-of-time"_s, [](App &app) { redeem(app, number); }},
        {u"S13_used"_s, u"out-of-time"_s, [](App &app) { redeem(app, u"USEDUSEDUSEDUSED"_s); }},
        {u"S13_error"_s, u"out-of-time"_s,
         [](App &app) {
             fail(app, u"SubmitVoucher"_s, u"INTERNAL"_s);
             redeem(app, voucher);
         }},
        {u"S14_added"_s, u"out-of-time"_s, [](App &app) { redeem(app, voucher); }},
        {u"S15_added-elsewhere"_s, u"out-of-time"_s,
         [](App &app) {
             openAddTime(app);
             app.session.account.takeVoucher(
                 {.newExpiry = QDateTime(QDate(2027, 2, 26), QTime(12, 0), QTimeZone::UTC)});
         }},
        {u"S16_ready"_s, u"first-start"_s,
         [](App &app) {
             showNewAccount(app);
             press(app, u"Redeem voucher"_s);
             app.fill(u"Enter voucher code"_s, voucher);
             press(app, u"Redeem"_s);
             press(app, u"Next"_s);
         }},
    };
    return all;
}
