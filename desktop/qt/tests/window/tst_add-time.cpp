// SPDX-License-Identifier: GPL-3.0-or-later
// Time for the account, and the way of a new one. The cases of account-expiry.spec.ts and
// account.spec.ts. That nothing moves on any page of the account is at the end.
#include "app-for-tests.h"
#include "other-account.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QTimeZone>

#include <algorithm>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString number = u"1234123412341234"_s;
const QString voucher = u"AAAABBBBCCCCDDDD"_s;
const QString field = u"Enter voucher code"_s;

void click(AppForTests &app, const QString &name) {
    app.waitFor(name);
    app.click(name, QAccessible::Button);
}

void open(AppForTests &app, Route route) {
    app.session.navigation.push(route);
    QTRY_VERIFY(app.route() == route && app.items(u"Page"_s).size() == 1);
}

bool hasTitle(AppForTests &app, const QString &title) {
    return app.has(title, QAccessible::Heading);
}

// As if the time that was read last was old.
void setExpiry(AppForTests &app, qint64 seconds) {
    const auto expiry = QDateTime::currentDateTimeUtc().addSecs(seconds);
    app.session.account.takeVoucher({.newExpiry = expiry});
}

constexpr qint64 day = 24 * 60 * 60;

using Layout = QMap<QString, QRectF>;

// Where everything on the page is that can be clicked, by its place in the tree, because names change.
Layout measure(AppForTests &app) {
    app.window.grabWindow();
    Layout layout;
    const auto *page = app.item(u"page-host"_s);
    for (const auto &type : {u"BaseButton"_s, u"FieldInput"_s, u"Heading"_s}) {
        const auto items = app.items(type);
        for (int i = 0, n = 0; i < items.size(); ++i) {
            const auto *item = items.at(i);
            if (!page->isAncestorOf(item))
                continue;
            layout.insert(u"%1 %2"_s.arg(type).arg(n++),
                          item->mapRectToScene(QRectF({}, item->size())));
        }
    }
    return layout;
}

} // namespace

class AddTimeTest : public QObject {
    Q_OBJECT

private slots:
    void opensTheShopWithALogin() {
        AppForTests app;
        open(app, Route::Expired);
        QVERIFY(hasTitle(app, u"Add time"_s));
        QCOMPARE(app.description(u"Buy more credit"_s), u"Opens externally"_s);
        app.service.holdNext(u"GetWwwAuthToken"_s);
        click(app, u"Buy more credit"_s);
        QVERIFY(!app.isEnabled(u"Buy more credit"_s));
        app.release(u"GetWwwAuthToken"_s);
        QTRY_COMPARE(app.openedLinks, QList{QUrl(u"https://mullvad.net/account/?token=token"_s)});
        QTRY_VERIFY(app.isEnabled(u"Buy more credit"_s));
    }

    void disconnectsWhenMullvadBlocks() {
        AppForTests app(u"out-of-time-blocked"_s);
        open(app, Route::Expired);
        QTRY_VERIFY(hasTitle(app, u"Out of time"_s));
        QVERIFY(!app.isEnabled(u"Buy more credit"_s));
        click(app, u"Disconnect"_s);
        QCOMPARE(app.waitForRequest(u"DisconnectTunnel"_s), u"desktop gui-expired-account"_s);
        QTRY_VERIFY(app.isEnabled(u"Buy more credit"_s));
        QVERIFY(!app.has(u"Disconnect"_s));
    }

    void turnsOffLockdownModeFirst() {
        AppForTests app(u"locked-down"_s);
        open(app, Route::Expired);
        const QString question = u"You need to disable \"Lockdown mode\" in order to access the "
                                 "Internet to add time."_s;
        click(app, u"Buy more credit"_s);
        QVERIFY(app.has(question, QAccessible::Dialog));
        QVERIFY(app.openedLinks.isEmpty());
        QVERIFY(app.isChecked(u"Lockdown mode"_s));
        app.click(u"Lockdown mode"_s, QAccessible::CheckBox);
        QTRY_VERIFY(!app.isChecked(u"Lockdown mode"_s));
        click(app, u"Close"_s);
        QTRY_VERIFY(!app.has(question, QAccessible::Dialog));
        QTRY_VERIFY(!app.session.connection.state().lockedDown);
        click(app, u"Buy more credit"_s);
        QTRY_COMPARE(app.openedLinks.size(), 1);
    }

    // Time that is added early must not take the user away from the page.
    void staysWhenTheTimeWasNotOver() {
        AppForTests app;
        open(app, Route::Expired);
        setExpiry(app, 200 * day);
        QTRY_COMPARE(app.description(u"Account settings"_s), u"Happy Mole 199 days left"_s);
        QCOMPARE(app.route(), Route::Expired);
        open(app, Route::RedeemVoucher);
        setExpiry(app, 100 * day);
        QCOMPARE(app.route(), Route::RedeemVoucher);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Expired);
        setExpiry(app, -day);
        QTRY_VERIFY(hasTitle(app, u"Out of time"_s));
        // The notice leads to the page that is open already.
        const auto length = app.session.navigation.length();
        click(app, u"Add time"_s);
        QCOMPARE(app.session.navigation.length(), length);
    }

    void saysThatTimeWasAddedElsewhere() {
        AppForTests app(u"out-of-time"_s);
        open(app, Route::Expired);
        QTRY_VERIFY(hasTitle(app, u"Out of time"_s));
        const QDateTime expiry(QDate(2099, 2, 26), QTime(12, 0), QTimeZone::UTC);
        app.session.account.takeVoucher({.newExpiry = expiry});
        QTRY_COMPARE(app.route(), Route::TimeAdded);
        QVERIFY(hasTitle(app, u"Time was successfully added"_s));
        click(app, u"Next"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        QCOMPARE(app.session.navigation.length(), 1);
    }

    void aVoucherOnItsWayDoesNotHoldUpTheNextAccount() {
        AppForTests app;
        open(app, Route::RedeemVoucher);
        app.service.holdNext(u"SubmitVoucher"_s);
        app.fill(field, voucher);
        app.press(Qt::Key_Return);
        waitForCall(app.service, u"SubmitVoucher"_s);
        switchAccount(app);
        QTRY_VERIFY(!app.has(u"Verifying voucher..."_s));
        app.fill(field, voucher);
        QVERIFY(app.isEnabled(u"Redeem"_s));
        app.service.release(u"SubmitVoucher"_s);
    }

    void redeemsAVoucher() {
        AppForTests app(u"out-of-time"_s);
        open(app, Route::Expired);
        QTRY_VERIFY(hasTitle(app, u"Out of time"_s));
        click(app, u"Redeem voucher"_s);
        QTRY_COMPARE(app.route(), Route::RedeemVoucher);
        QVERIFY(!app.isEnabled(u"Redeem"_s));
        app.fill(field, voucher.toLower().chopped(1));
        QVERIFY(!app.isEnabled(u"Redeem"_s));
        app.press(Qt::Key_Return);
        QVERIFY(!app.service.takeCalls().contains(u"SubmitVoucher"_s));
        app.type(u"d"_s);
        app.service.holdNext(u"SubmitVoucher"_s);
        app.takeAnnouncements();
        app.press(Qt::Key_Return);
        QCOMPARE(app.waitForRequest(u"SubmitVoucher"_s), voucher);
        QCOMPARE(app.takeAnnouncements(), QStringList{u"Verifying voucher..."_s});
        QVERIFY(!app.isEnabled(u"Redeem"_s));
        app.service.release(u"SubmitVoucher"_s);
        QTRY_COMPARE(app.route(), Route::VoucherSuccess);
        QVERIFY(hasTitle(app, u"Voucher was successfully redeemed"_s));
        // It counts at once.
        QCOMPARE(app.description(u"Account settings"_s), u"Happy Mole 59 days left"_s);
        // The page to add time has nothing left to do.
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::TimeAdded);
        click(app, u"Next"_s);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void saysWhatIsWrongWithAVoucher() {
        AppForTests app;
        open(app, Route::RedeemVoucher);
        app.fill(field, number);
        click(app, u"Redeem"_s);
        app.waitFor(u"Voucher code is invalid."_s);
        QVERIFY(app.has(u"It looks like you’ve entered an account number instead of a voucher "
                        "code. If you would like to change the active account, please log out "
                        "first."_s));
        QVERIFY(app.isEnabled(u"Redeem"_s));
        app.service.failNext(u"SubmitVoucher"_s, u"INTERNAL"_s);
        click(app, u"Redeem"_s);
        app.waitFor(u"An error occurred."_s);
        click(app, u"Cancel"_s);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void readsTheResultAndContinuesWithTheKeyboard() {
        const auto next = u"Next"_s;
        const auto start = u"Start using the app"_s;
        for (const auto &size : {QSize(800, 640), QSize(640, 480)}) {
            QRectF action;
            const auto check = [&](AppForTests &app, const QString &message, QAccessible::Role role,
                                   const QString &button) {
                app.window.grabWindow();
                const auto *label = app.control(message, role);
                const auto *go = app.control(button, QAccessible::Button);
                const auto rect = go->mapRectToScene(go->boundingRect());
                if (action.isNull())
                    action = rect;
                QCOMPARE(rect, action);
                QVERIFY(rect.bottom() <= size.height());
                const auto items = app.items(u"QQuickItem"_s);
                const auto mark = std::ranges::find_if(items, [](const QQuickItem *item) {
                    return item->isVisible() && item->property("glyph").toString() == u"positive"_s;
                });
                QVERIFY(mark != items.end());
                const auto icon = (*mark)->mapRectToScene((*mark)->boundingRect());
                const auto text = label->mapRectToScene(label->boundingRect());
                QVERIFY(icon.bottom() < text.top());
                QVERIFY(text.bottom() < rect.top());
                QVERIFY(qAbs(icon.center().x() - rect.center().x()) <= 0.5);
                QVERIFY(qAbs(text.center().x() - rect.center().x()) <= 0.5);
                app.press(Qt::Key_Tab);
                QCOMPARE(app.focusName(), button);
                app.press(Qt::Key_Return);
            };
            {
                AppForTests app(u"out-of-time"_s);
                app.resize(size);
                open(app, Route::Expired);
                setExpiry(app, 30 * day);
                QTRY_COMPARE(app.route(), Route::TimeAdded);
                check(app, u"Time was successfully added"_s, QAccessible::Heading, next);
                QTRY_COMPARE(app.route(), Route::Main);
            }
            AppForTests app(u"first-start"_s);
            app.resize(size);
            open(app, Route::Login);
            click(app, u"Create new account"_s);
            QTRY_COMPARE(app.route(), Route::Expired);
            click(app, u"Redeem voucher"_s);
            app.fill(field, voucher);
            app.press(Qt::Key_Return);
            QTRY_COMPARE(app.route(), Route::VoucherSuccess);
            check(app, u"Voucher was successfully redeemed"_s, QAccessible::Heading, next);
            QTRY_COMPARE(app.route(), Route::SetupFinished);
            QVERIFY(hasTitle(app, u"You\u2019re all set!"_s));
            check(app,
                  u"Go ahead and start using the app to begin reclaiming your online privacy."_s,
                  QAccessible::StaticText, start);
            QTRY_COMPARE(app.route(), Route::Main);
            QVERIFY(app.openedLinks.isEmpty());
        }
    }

    void leadsANewAccountToItsFirstConnection() {
        AppForTests app(u"first-start"_s);
        open(app, Route::Login);
        click(app, u"Create new account"_s);
        QTRY_COMPARE(app.route(), Route::Expired);
        QVERIFY(hasTitle(app, u"Congrats!"_s));
        QVERIFY(app.has(u"4321 4321 4321 4321"_s));
        QVERIFY(app.has(u"Device name: Happy Mole"_s));
        click(app, u"Copy account number"_s);
        QCOMPARE(QGuiApplication::clipboard()->text(), u"4321432143214321"_s);
        click(app, u"More information"_s);
        click(app, u"Got it!"_s);
        click(app, u"Redeem voucher"_s);
        QTRY_COMPARE(app.route(), Route::RedeemVoucher);
        app.fill(field, voucher);
        click(app, u"Redeem"_s);
        QTRY_COMPARE(app.route(), Route::VoucherSuccess);
        click(app, u"Next"_s);
        QTRY_COMPARE(app.route(), Route::SetupFinished);
        QVERIFY(!app.has(u"Learn about privacy"_s));
        click(app, u"Start using the app"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        QVERIFY(app.openedLinks.isEmpty());
        QVERIFY(!app.session.account.login().isNewAccount());
        QVERIFY(app.isEnabled(u"Mullvad"_s));
    }

    // The user went back while it was created, and still has to save its number.
    void showsTheNumberAlsoAfterGoingBack() {
        AppForTests app(u"first-start"_s);
        open(app, Route::Login);
        app.service.holdNext(u"CreateNewAccount"_s);
        click(app, u"Create new account"_s);
        waitForCall(app.service, u"CreateNewAccount"_s);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Main);
        app.service.release(u"CreateNewAccount"_s);
        QTRY_COMPARE(app.route(), Route::Expired);
        QVERIFY(hasTitle(app, u"Congrats!"_s));
    }

    // Each step changes the state of a page, and what can be clicked stays where it is.
    void nothingMoves_data() {
        QTest::addColumn<QString>("scene");
        QTest::addColumn<Route>("route");
        QTest::addColumn<QList<std::function<void(AppForTests &)>>>("steps");
        using App = AppForTests;
        const auto logIn = [](App &app) {
            app.session.account.logIn(number);
            QTRY_VERIFY(app.session.account.login().phase != account::LoginPhase::Working);
        };
        const auto failLogin = [logIn](App &app) {
            app.service.failNext(u"LoginAccount"_s, u"UNAVAILABLE"_s);
            logIn(app);
        };
        QTest::newRow("login") << u"logged-out"_s << Route::Login
                               << QList<std::function<void(App &)>>{
                                      failLogin,
                                      [](App &app) {
                                          app.service.takeCalls();
                                          app.service.holdNext(u"LoginAccount"_s);
                                          app.session.account.logIn(number);
                                      },
                                      [](App &app) {
                                          app.release(u"LoginAccount"_s);
                                          QTRY_VERIFY(app.session.account.isLoggedIn());
                                      }};
        QTest::newRow("create") << u"first-start"_s << Route::Login
                                << QList<std::function<void(App &)>>{
                                       [](App &app) {
                                           app.service.failNext(u"CreateNewAccount"_s,
                                                                u"UNAVAILABLE"_s);
                                           app.session.account.createAccount();
                                           app.waitFor(u"Failed to create account"_s);
                                       },
                                       [](App &app) {
                                           app.service.takeCalls();
                                           app.service.holdNext(u"CreateNewAccount"_s);
                                           app.session.account.createAccount();
                                       },
                                       [](App &app) {
                                           app.release(u"CreateNewAccount"_s);
                                           QTRY_VERIFY(app.session.account.isLoggedIn());
                                       }};
        QTest::newRow("account") << u"logged-in"_s << Route::Account
                                 << QList<std::function<void(App &)>>{
                                        [](App &app) { setExpiry(app, -day); },
                                        [](App &app) {
                                            app.service.failNext(u"GetAccountData"_s,
                                                                 u"UNAVAILABLE"_s);
                                            app.session.account.readTimeAgain();
                                        },
                                        [](App &app) { click(app, u"Show account number"_s); },
                                        [](App &app) { click(app, u"Copy account number"_s); },
                                        [](App &app) {
                                            app.service.holdNext(u"LogoutAccount"_s);
                                            click(app, u"Log out"_s);
                                        }};
        QTest::newRow("deletion") << u"logged-in"_s << Route::DeleteAccountConfirmation
                                  << QList<std::function<void(App &)>>{
                                         [](App &app) { click(app, u"Delete"_s); },
                                         [](App &app) {
                                             app.service.failNext(u"DeleteAccount"_s,
                                                                  u"UNAVAILABLE"_s);
                                             app.fill(u"Account number must match"_s, number);
                                             click(app, u"Delete"_s);
                                             app.waitFor(u"Unable to reach API"_s);
                                         },
                                         [](App &app) { click(app, u"Show account number"_s); }};
        QTest::newRow("voucher") << u"logged-in"_s << Route::RedeemVoucher
                                 << QList<std::function<void(App &)>>{
                                        [](App &app) {
                                            app.fill(field, number);
                                            app.service.holdNext(u"SubmitVoucher"_s);
                                            click(app, u"Redeem"_s);
                                        },
                                        [](App &app) {
                                            app.release(u"SubmitVoucher"_s);
                                            app.waitFor(u"Voucher code is invalid."_s);
                                        }};
    }

    void nothingMoves() {
        QFETCH(const QString, scene);
        QFETCH(const Route, route);
        QFETCH(const QList<std::function<void(AppForTests &)>>, steps);
        for (const auto &size : {QSize(800, 640), QSize(640, 480)}) {
            AppForTests app({.scene = scene, .loginResultTime = std::chrono::hours(1)});
            app.resize(size);
            open(app, route);
            const auto before = measure(app);
            QVERIFY(before.size() >= 3);
            for (int i = 0; i < steps.size(); ++i) {
                steps.at(i)(app);
                const auto now = measure(app);
                for (const auto &[name, place] : before.asKeyValueRange()) {
                    QCOMPARE(qMakePair(name, now.value(name)), qMakePair(name, place));
                }
            }
        }
    }
};

QTEST_MAIN(AddTimeTest)
#include "tst_add-time.moc"
