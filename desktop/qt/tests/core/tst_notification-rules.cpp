// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/notification-evaluation.spec.ts, and what main/notification-controller.ts does besides.
#include "desktop/notification-rules.h"
#include "desktop/notification-texts.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;
using namespace krtek;
using namespace krtek::desktop;
using enum krtek::tunnel::Phase;

namespace {

const Catalog catalog;

Notification about(Subject subject, Severity severity, const QString &text = u"text"_s) {
    return {.subject = subject, .severity = severity, .text = text};
}

struct Rules {
    explicit Rules(NotificationRules::Times times = {})
        : rules([this] { return situation; }, times) {
        QObject::connect(&rules, &NotificationRules::shown, &rules,
                         [this](quint64 id, const Notification &notification) {
                             visible.insert(id, notification.text);
                             lastId = id;
                             ++shown;
                         });
        QObject::connect(&rules, &NotificationRules::closed, &rules,
                         [this](quint64 id) { visible.remove(id); });
        QObject::connect(&rules, &NotificationRules::dotChanged, &rules,
                         [this](bool hasDot) { dot = hasDot; });
    }

    bool tunnel(tunnel::Phase phase, bool leaks = false) {
        tunnel::State state{.phase = phase};
        state.error.cause = tunnel::ErrorCause::IsOffline;
        if (leaks)
            state.error.blockingError = tunnel::FirewallError();
        return tunnel(state);
    }
    bool tunnel(const tunnel::State &state) {
        return rules.notifyTunnel(state, tunnelNotification(state, false, blocks, catalog));
    }

    NotificationRules::Situation situation;
    NotificationRules rules;
    // Whether Mullvad's firewall rules are there.
    bool blocks = true;
    QMap<quint64, QString> visible;
    quint64 lastId = 0;
    int shown = 0;
    bool dot = false;
};

const versions::VersionInfo update{.suggested = versions::Upgrade{.version = u"2100.1"_s}};
const versions::VersionInfo unsupported{.supported = false};

} // namespace

class NotificationRulesTest : public QObject {
    Q_OBJECT

private slots:
    void takesBackUnsecureWhenLockdownModeIsTurnedOn() {
        Rules test;
        QVERIFY(test.tunnel(Disconnected));
        QCOMPARE(test.visible.size(), 1);
        QVERIFY(!test.tunnel({.phase = Disconnected, .lockedDown = true}));
        QVERIFY(test.visible.isEmpty());
    }

    void showsImportantOnesWhateverTheSetting() {
        for (const auto &info : {update, unsupported}) {
            const auto notification = *versionNotification(info, true, catalog);
            for (const bool wantsAll : {true, false}) {
                Rules test;
                test.situation.wantsAll = wantsAll;
                QVERIFY(test.rules.notify(notification));
            }
        }
    }

    // "should show an error once while the daemon goes on trying"
    void showsAnErrorOnceWhileTheServiceGoesOnTrying() {
        using enum tunnel::Phase;
        Rules test;
        QVERIFY(test.tunnel(Error));
        QTRY_COMPARE(test.shown, 1);
        for (const auto phase : {Connecting, Disconnecting, Error, Disconnecting, Error})
            QVERIFY(!test.tunnel(phase));
        // The error is still there, so what was said about it is too.
        QCOMPARE(test.visible.size(), 1);
        // Now nothing is blocked any more.
        QVERIFY(test.tunnel(Error, true));
        QVERIFY(test.tunnel(Disconnected));
        QVERIFY(test.tunnel(Error));
        // As when the computer sleeps.
        test.rules.forgetTunnel();
        QVERIFY(test.visible.isEmpty());
        QVERIFY(test.tunnel(Error));
        // The same cause can need something else from the user.
        const auto refused = [&test](tunnel::AuthFailure failure) {
            tunnel::State state{.phase = Error};
            state.error.cause = tunnel::ErrorCause::AuthFailed;
            state.error.authFailure = failure;
            return test.tunnel(state);
        };
        QVERIFY(refused(tunnel::AuthFailure::TooManyConnections));
        QVERIFY(!refused(tunnel::AuthFailure::TooManyConnections));
        QVERIFY(refused(tunnel::AuthFailure::ExpiredAccount));
    }

    void showsAnErrorOnceItIsTrue() {
        using enum tunnel::Phase;
        Rules test;
        test.blocks = false;
        QVERIFY(!test.tunnel(Error));
        // Nothing is told about the tries either.
        for (const auto phase : {Connecting, Error, Disconnecting, Error, Connecting})
            QVERIFY(!test.tunnel(phase));
        test.blocks = true;
        QVERIFY(test.tunnel(Error));
        QVERIFY(!test.tunnel(Error));
        QCOMPARE(test.visible.size(), 1);

        // The same if it was told before the rules were gone.
        test.blocks = false;
        QVERIFY(!test.tunnel(Error));
        QVERIFY(test.visible.isEmpty());
        test.blocks = true;
        QVERIFY(test.tunnel(Error));
        // As when the service says first that the rules are gone.
        test.rules.withdraw(Subject::Tunnel);
        QVERIFY(!test.tunnel(Connecting));
        QVERIFY(test.tunnel(Error));
    }

    void showsSomeOnlyOnce() {
        Rules test;
        const auto notification = *versionNotification(unsupported, true, catalog);
        QVERIFY(test.rules.notify(notification));
        QVERIFY(!test.rules.notify(notification));
        QCOMPARE(test.shown, 1);
        // Another one about the same is another one.
        QVERIFY(test.rules.notify(*versionNotification(update, true, catalog)));
    }

    void saysNothingWhileTheWindowIsOpen() {
        Rules test;
        test.situation.windowVisible = true;
        const auto notification = *versionNotification(unsupported, true, catalog);
        QVERIFY(!test.rules.notify(notification));
        QVERIFY(test.dot);
        // It was not shown yet, so it still can be.
        test.situation.windowVisible = false;
        QVERIFY(test.rules.notify(notification));
    }

    void saysAStateOnce_data() {
        QTest::addColumn<tunnel::Phase>("phase");
        QTest::newRow("connected") << Connected;
        QTest::newRow("disconnected") << Disconnected;
    }
    void saysAStateOnce() {
        QFETCH(tunnel::Phase, phase);
        Rules test;
        QVERIFY(test.tunnel(phase));
        QVERIFY(!test.tunnel(phase));
        QVERIFY(test.tunnel(Connecting));
        QVERIFY(test.tunnel(phase));
    }

    void saysOnceThatRangesAreNotProtected() {
        Rules test;
        const auto tell = [&](std::optional<bool> isUnprotected) {
            return test.rules.notifyWhile(isUnprotected, unprotectedNotification(catalog));
        };
        QVERIFY(!tell({}));
        QVERIFY(!tell(false));
        QVERIFY(tell(true));
        // Other details change, and the service is gone for a while.
        QVERIFY(!tell(true));
        QVERIFY(!tell({}));
        QVERIFY(!tell(true));
        // Something else that lasts has nothing to do with it.
        QVERIFY(!test.rules.notifyWhile(
            false, tableNotification(networks::MullvadTableProblem::Refused, catalog)));
        QCOMPARE(test.shown, 1);
        QCOMPARE(test.visible.size(), 1);
        QVERIFY(!tell(false));
        QVERIFY(test.visible.isEmpty());
        // The setting doesn't turn it off.
        test.situation.wantsAll = false;
        QVERIFY(tell(true));
        tell(false);
        // The window says it already.
        test.situation.windowVisible = true;
        QVERIFY(!tell(true));
        QCOMPARE(test.shown, 2);
    }

    void followsTheSettingForTheTunnel() {
        Rules test;
        QVERIFY(test.tunnel(Disconnected));
        test.situation.wantsAll = false;
        QVERIFY(!test.tunnel(Disconnected));
        QVERIFY(!test.tunnel(Connecting));
        QVERIFY(!test.tunnel(tunnel::Phase::Error));
        QVERIFY(test.tunnel(tunnel::Phase::Error, true));
    }

    void keepsOneAboutEachSubject() {
        Rules test;
        test.rules.notify(about(Subject::Tunnel, Severity::High, u"old"_s));
        test.rules.notify(about(Subject::Ranges, Severity::High, u"ranges"_s));
        test.rules.notify(about(Subject::Tunnel, Severity::Low, u"new"_s));
        QCOMPARE(test.visible.values(), (QStringList{u"ranges"_s, u"new"_s}));
    }

    void closesTheLessImportantOnesByItself() {
        Rules test({.info = 1ms});
        test.rules.notify(about(Subject::Tunnel, Severity::Info));
        test.rules.notify(about(Subject::Ranges, Severity::High));
        QCOMPARE(test.visible.size(), 2);
        QTRY_COMPARE(test.visible.size(), 1);
        QTest::qWait(20);
        QCOMPARE(test.visible.size(), 1);
    }

    void waitsBeforeItSaysThatItConnects() {
        Rules test({.wait = 1ms});
        QVERIFY(test.tunnel(Connecting));
        QCOMPARE(test.shown, 0);
        QTRY_COMPARE(test.visible.values(), QStringList{u"Connecting"_s});

        // Faster than that, only the result is worth a word.
        QVERIFY(test.tunnel(Connecting));
        QVERIFY(test.tunnel(Connected));
        QTest::qWait(20);
        QCOMPARE(test.visible.values(), QStringList{u"Connected"_s});
        QCOMPARE(test.shown, 2);
        // Also if there is nothing to say about the result, or the window was opened meanwhile.
        QVERIFY(test.tunnel(Connecting));
        QVERIFY(!test.tunnel(Disconnecting));
        QTest::qWait(20);
        QVERIFY(test.visible.isEmpty());
        QVERIFY(test.tunnel(Connecting));
        test.situation.windowVisible = true;
        QTest::qWait(20);
        QCOMPARE(test.shown, 2);
    }

    void hasADotWhileSomethingImportantApplies() {
        Rules test;
        test.rules.notify(about(Subject::Tunnel, Severity::Low));
        QVERIFY(!test.dot);
        test.rules.notify(about(Subject::NewVersion, Severity::Medium));
        QVERIFY(test.dot);
        // The user has closed it, but it is still true.
        test.rules.onClosed(test.lastId);
        test.visible.remove(test.lastId);
        QVERIFY(test.dot);
        test.rules.withdraw(Subject::NewVersion);
        QVERIFY(!test.dot);

        test.rules.notify(about(Subject::Tunnel, Severity::High));
        test.rules.closeAll();
        QVERIFY(test.visible.isEmpty());
        QVERIFY(test.dot);
        test.situation.windowVisible = true;
        test.rules.notify(about(Subject::Tunnel, Severity::Info));
        QVERIFY(!test.dot);
        QVERIFY(!test.rules.hasDot());
    }

    void namesTheServer() {
        tunnel::State state{.phase = Connected};
        const auto text = [&] { return tunnelNotification(state, false, true, catalog)->text; };
        QCOMPARE(text(), u"Connected"_s);
        state.relay = {.location = tunnel::Location{.hostname = u"se-got-001"_s}};
        QCOMPARE(text(), u"Connected to se-got-001"_s);
        state.phase = Connecting;
        QCOMPARE(text(), u"Connecting to se-got-001"_s);
        QVERIFY(tunnelNotification(state, false, true, catalog)->waits);
        state.phase = Disconnected;
        QCOMPARE(text(), u"Disconnected and unsecure"_s);
        // The user has asked for that.
        state.lockedDown = true;
        QVERIFY(!tunnelNotification(state, false, true, catalog));
    }

    void saysWhatIsWrongWithTheTunnel() {
        tunnel::State state{.phase = tunnel::Phase::Error};
        state.error.cause = tunnel::ErrorCause::IsOffline;
        // Not while nothing is blocked.
        QVERIFY(!tunnelNotification(state, true, false, catalog));
        const auto blocking = *tunnelNotification(state, true, true, catalog);
        QCOMPARE(blocking.severity, Severity::Low);
        QVERIFY(blocking.text.startsWith(u"Your device is offline."));
        QVERIFY(blocking.text.contains(u"split tunneling"));
        state.error.blockingError = tunnel::FirewallError();
        QCOMPARE(tunnelNotification(state, false, true, catalog)->severity, Severity::High);
        QCOMPARE(tunnelNotification(state, false, false, catalog)->severity, Severity::High);
    }

    // The page about upgrades can't make one on Linux.
    void leadsToThePageWithTheReleases() {
        const auto releases = u"https://github.com/atmosphera-dev/krtek/releases"_s;
        const auto old = *versionNotification(unsupported, true, catalog);
        QCOMPARE(old.severity, Severity::High);
        QCOMPARE(old.link->url, releases);
        const auto stable = *versionNotification(update, true, catalog);
        QCOMPARE(stable.severity, Severity::Medium);
        QCOMPARE(stable.link->url, releases);
        QCOMPARE(stable.text,
                 u"Update available. Install the latest app version to stay up to date"_s);
        const versions::VersionInfo beta{.suggested =
                                             versions::Upgrade{.version = u"2100.1-beta2"_s}};
        QCOMPARE(versionNotification(beta, true, catalog)->text,
                 u"Beta update available. Try out the newest beta version (2100.1-beta2)."_s);
        QVERIFY(!versionNotification({}, true, catalog));
        // Then the app has to be restarted first.
        QVERIFY(!versionNotification(unsupported, false, catalog));
    }

    void saysHowMuchTimeIsLeft() {
        const auto now = QDateTime::currentDateTimeUtc();
        const auto notification = timeNotification(now.addDays(2), now, catalog);
        QCOMPARE(notification.text, u"Account credit expires in 2 days. Buy more credit."_s);
        QCOMPARE(notification.severity, Severity::Medium);
        QVERIFY(notification.link->withLogin);
        QVERIFY(!notification.once);
        QVERIFY(timeOverNotification(catalog).once);
        QVERIFY(timeOverNotification(catalog).link->withLogin);
        QCOMPARE(outOfSyncNotification(catalog).severity, Severity::High);
        QCOMPARE(contactLostNotification(catalog).severity, Severity::High);
    }
};

QTEST_GUILESS_MAIN(NotificationRulesTest)
#include "tst_notification-rules.moc"
