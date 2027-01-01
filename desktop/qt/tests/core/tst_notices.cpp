// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/home/main-rows.spec.ts, blocking-internet.spec.ts, notification-evaluation.spec.ts and
// test/e2e/mocked/notifications.spec.ts.
#include "home/app-notices.h"
#include "home/notice.h"
#include "home/tunnel-error-texts.h"

#include <QMetaEnum>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::home;
using enum krtek::home::Status;

namespace {

const Catalog catalog;
const auto allAccess = {Access::Ready, Access::LoggedOut, Access::OutOfTime, Access::DeviceRemoved};
const tunnel::FirewallError generic{tunnel::FirewallErrorKind::Generic};

tunnel::State errorState(tunnel::ErrorCause cause, bool leaks = false) {
    tunnel::State state{.phase = tunnel::Phase::Error};
    state.error.cause = cause;
    if (leaks)
        state.error.blockingError = generic;
    return state;
}

QString titleOf(const AppNoticeInput &input) {
    const auto notice = appNotice(input, catalog);
    return notice ? notice->title : QString();
}

// Everything that can be said at once.
AppNoticeInput everything() {
    const auto now = QDateTime::currentDateTimeUtc();
    AppNoticeInput input;
    input.tunnel = errorState(tunnel::ErrorCause::StartTunnelError);
    input.settings.obfuscation.wireGuardPort = 101;
    input.portRanges = {{1, 50}, {51, 100}};
    input.consistent = false;
    input.versionInfo = {.supported = false,
                         .suggested = versions::Upgrade{.version = u"2027.1"_s}};
    input.expiry = now.addDays(2);
    input.now = now;
    input.newDevice = u"happy mole"_s;
    input.hasUnseenChanges = true;
    return input;
}

} // namespace

class NoticesTest : public QObject {
    Q_OBJECT

private slots:
    void saysNothingWithoutAReason() {
        QCOMPARE(noticeKind({.known = true, .access = Access::Ready}, {}), NoticeKind::Nothing);
        QCOMPARE(noticeContent({.state = {.known = true, .access = Access::Ready}}, catalog),
                 NoticeContent());
    }

    void saysNothingUntilTheStateIsKnown() {
        QCOMPARE(noticeKind({.access = Access::OutOfTime},
                            {.wireGuardProblem = true, .notification = true}),
                 NoticeKind::Nothing);
    }

    void neverHidesThatTrafficMightLeak() {
        for (const auto access : allAccess)
            QCOMPARE(noticeKind({.known = true, .mullvad = Error, .access = access},
                                {.wireGuardProblem = true, .notification = true}),
                     NoticeKind::Notification);
    }

    void putsUnprotectedRangesBelowAnErrorButAboveTheRest() {
        for (const auto mullvad : {Disconnected, Connecting, Blocked, Connected}) {
            for (const auto access : allAccess) {
                const HomeState state{
                    .known = true, .mullvad = mullvad, .access = access, .unprotected = true};
                QCOMPARE(noticeKind(state, {.wireGuardProblem = true, .notification = true}),
                         NoticeKind::RangesUnprotected);
            }
        }
        QCOMPARE(noticeKind({.known = true, .mullvad = Error, .unprotected = true},
                            {.wireGuardProblem = true, .notification = true}),
                 NoticeKind::Notification);
    }

    void answersWhatTheUserJustDid() {
        HomeState state{.known = true, .mullvad = Connecting, .access = Access::OutOfTime};
        QCOMPARE(noticeKind(state, {.notification = true}), NoticeKind::OutOfTime);
        QCOMPARE(noticeKind(state, {.wireGuardProblem = true, .notification = true}),
                 NoticeKind::WireGuardProblem);
        QCOMPARE(noticeKind(state, {.mullvadProblem = true, .wireGuardProblem = true}),
                 NoticeKind::MullvadProblem);
        state.unprotected = true;
        QCOMPARE(noticeKind(state, {.mullvadProblem = true}), NoticeKind::RangesUnprotected);
        state.unprotected = false;
        state.mullvad = Error;
        QCOMPARE(noticeKind(state, {.wireGuardProblem = true, .notification = true}),
                 NoticeKind::Notification);
        const auto notice = noticeContent(
            {.state = {.known = true, .access = Access::Ready}, .wireGuardProblem = u"Not saved"_s},
            catalog);
        QCOMPARE(notice.title, u"WireGuard"_s);
        QCOMPARE(notice.text, u"Not saved"_s);
        const auto mullvad = noticeContent(
            {.state = {.known = true, .access = Access::Ready}, .mullvadProblem = u"No answer"_s},
            catalog);
        QCOMPARE(mullvad.title, u"Mullvad"_s);
        QCOMPARE(mullvad.text, u"No answer"_s);
    }

    void putsTheAccountFirst() {
        QCOMPARE(noticeKind({.known = true, .mullvad = Connecting, .access = Access::DeviceRemoved},
                            {.notification = true}),
                 NoticeKind::DeviceRemoved);
        QVERIFY(loginUnblocksInternet(Connecting));
        QVERIFY(!loginUnblocksInternet(Disconnected));
        const auto warned = noticeContent(
            {.state = {.known = true, .mullvad = Blocked, .access = Access::DeviceRemoved}},
            catalog);
        const auto plain = noticeContent(
            {.state = {.known = true, .access = Access::DeviceRemoved}, .busy = true}, catalog);
        QVERIFY(warned.text.endsWith(u"Going to login will unblock the Internet on this device."));
        QCOMPARE(warned.textLines, 5);
        QCOMPARE(warned.action, NoticeAction::GoToLogin);
        QVERIFY(warned.actionEnabled);
        QVERIFY(plain.text.endsWith(u"you will need to log back in."));
        QVERIFY(!plain.actionEnabled);
        const auto outOfTime =
            noticeContent({.state = {.known = true, .access = Access::OutOfTime}}, catalog);
        QCOMPARE(outOfTime.action, NoticeAction::AddTime);
        QCOMPARE(outOfTime.actionText, u"Add time"_s);
    }

    void explainsBlockedTrafficBeforeOtherNotices() {
        HomeState state{.known = true, .mullvad = Connecting, .access = Access::Ready};
        QCOMPARE(noticeKind(state, {.notification = true}), NoticeKind::Connecting);
        QVERIFY(noticeContent({.state = state}, catalog).inProgress);
        state.mullvad = Blocked;
        QCOMPARE(noticeKind(state, {.notification = true}), NoticeKind::Blocked);
        state.mullvad = Disconnected;
        state.note = TrafficNote::Lockdown;
        QCOMPARE(noticeKind(state, {.notification = true}), NoticeKind::Traffic);
        state.note = TrafficNote::Direct;
        QCOMPARE(noticeKind(state, {.notification = true}), NoticeKind::Notification);
        QCOMPARE(noticeKind(state, {}), NoticeKind::Traffic);
        const auto note = noticeContent({.state = state}, catalog);
        QCOMPARE(note.shape, NoticeShape::Plain);
        QCOMPARE(note.text, u"Other traffic goes out directly."_s);
    }

    void saysBeforeAllElseThatNothingIsBlocked() {
        using enum networks::MullvadTableProblem;
        for (const auto mullvad : {Connected, Connecting, Blocked, Disconnected, Error}) {
            HomeState state{.known = true,
                            .mullvad = mullvad,
                            .access = Access::OutOfTime,
                            .unprotected = true,
                            .tableProblem = Refused};
            QCOMPARE(noticeKind(
                         state,
                         {.mullvadProblem = true, .wireGuardProblem = true, .notification = true}),
                     NoticeKind::NothingBlocked);
            const auto refused =
                noticeContent({.state = state, .unblock = UnblockAction::Disconnect}, catalog);
            QCOMPARE(refused.text, u"The system refused the firewall, so nothing is blocked. "
                                   "Krtek keeps trying."_s);
            // There is nothing to unblock.
            QCOMPARE(refused.action, NoticeAction::Nothing);
            state.tableProblem = OwnedByAnother;
            QCOMPARE(noticeContent({.state = state}, catalog).text,
                     u"Another program has taken over Krtek’s firewall table, so nothing is "
                     "blocked. Krtek blocks again when that program lets it go."_s);
        }
        QCOMPARE(noticeKind({.tableProblem = Refused}, {}), NoticeKind::Nothing);
    }

    void unblocksOnlyWithoutAnAccount() {
        const auto blocked = errorState(tunnel::ErrorCause::IsOffline);
        const tunnel::State lockedDown{.phase = tunnel::Phase::Disconnected, .lockedDown = true};
        QCOMPARE(unblockAction(blocked, Access::LoggedOut), UnblockAction::Disconnect);
        QCOMPARE(unblockAction(lockedDown, Access::LoggedOut), UnblockAction::TurnOffLockdown);
        for (const auto access : {Access::Ready, Access::OutOfTime, Access::DeviceRemoved}) {
            QCOMPARE(unblockAction(blocked, access), UnblockAction::Nothing);
            QCOMPARE(unblockAction(lockedDown, access), UnblockAction::Nothing);
        }
        QCOMPARE(unblockAction(errorState(tunnel::ErrorCause::IsOffline, true), Access::LoggedOut),
                 UnblockAction::Nothing);
        QCOMPARE(unblockAction({.phase = tunnel::Phase::Disconnected}, Access::LoggedOut),
                 UnblockAction::Nothing);
        QCOMPARE(unblockAction({.phase = tunnel::Phase::Connected}, Access::LoggedOut),
                 UnblockAction::Nothing);
    }

    void keepsTheButtonToUnblockWithEveryNotice() {
        NoticeInput input{.state = {.known = true, .mullvad = Blocked},
                          .notification = appNotice(
                              {.tunnel = errorState(tunnel::ErrorCause::IsOffline)}, catalog),
                          .unblock = UnblockAction::Disconnect};
        auto notice = noticeContent(input, catalog);
        QCOMPARE(notice.shape, NoticeShape::Plain);
        QVERIFY(notice.text.startsWith(u"Your device is offline."));
        QCOMPARE(notice.actionText, u"Unblock"_s);
        input.wireGuardProblem = u"Not saved"_s;
        QCOMPARE(noticeContent(input, catalog).action, NoticeAction::Unblock);
        input.state.unprotected = true;
        input.busy = true;
        notice = noticeContent(input, catalog);
        QCOMPARE(notice.action, NoticeAction::Unblock);
        QVERIFY(!notice.actionEnabled);
        input.unblock = UnblockAction::Nothing;
        QCOMPARE(noticeContent(input, catalog).action, NoticeAction::Nothing);
    }

    void showsTheMostImportantOneFirst() {
        auto input = everything();
        QVERIFY(appNotice(input, catalog)->text.startsWith(u"The selected WireGuard port"));
        input.settings.obfuscation.wireGuardPort = 100;
        QCOMPARE(titleOf(input), u"BLOCKING INTERNET"_s);
        input.tunnel = {.phase = tunnel::Phase::Disconnected, .lockedDown = true};
        QCOMPARE(titleOf(input), u"BLOCKING INTERNET"_s);
        input.tunnel.lockedDown = false;
        QCOMPARE(titleOf(input), u"APP IS OUT OF SYNC"_s);
        input.consistent = true;
        QCOMPARE(titleOf(input), u"UNSUPPORTED VERSION"_s);
        input.versionInfo.supported = true;
        QCOMPARE(titleOf(input), u"ACCOUNT CREDIT EXPIRES SOON"_s);
        input.expiry = input.now.addDays(30);
        QCOMPARE(titleOf(input), u"NEW DEVICE CREATED"_s);
        input.newDevice.clear();
        QCOMPARE(titleOf(input), u"NEW VERSION INSTALLED"_s);
        input.hasUnseenChanges = false;
        QCOMPARE(titleOf(input), u"UPDATE AVAILABLE"_s);
        input.versionInfo.suggested.reset();
        QCOMPARE(titleOf(input), QString());
    }

    void warnsAboutAPortOnlyWhenItStopsMullvad() {
        auto input = everything();
        input.settings.obfuscation.wireGuardPort = 0;
        QVERIFY(!appNotice(input, catalog)->text.startsWith(u"The selected"));
        input.settings.obfuscation.wireGuardPort = 101;
        input.tunnel = {.phase = tunnel::Phase::Connected};
        QCOMPARE(titleOf(input), u"APP IS OUT OF SYNC"_s);
        input.tunnel = errorState(tunnel::ErrorCause::StartTunnelError, true);
        QCOMPARE(titleOf(input), u"NETWORK TRAFFIC MIGHT BE LEAKING"_s);
    }

    void tellsHowMuchTimeIsLeft() {
        AppNoticeInput input;
        input.now = QDateTime::currentDateTimeUtc();
        const auto textFor = [&](int hours) {
            input.expiry = input.now.addSecs(hours * 3600);
            return appNotice(input, catalog)->text;
        };
        QCOMPARE(textFor(47), u"1 day left. Buy more credit."_s);
        QCOMPARE(textFor(71), u"2 days left. Buy more credit."_s);
        QCOMPARE(textFor(23), u"Less than a day left. Buy more credit."_s);
        const auto notice = appNotice(input, catalog);
        QCOMPARE(notice->sideAction, NoticeSideAction::OpenLink);
        QVERIFY(notice->link.withLogin);
        input.expiry = input.now.addDays(-1);
        QVERIFY(!appNotice(input, catalog));
    }

    void onlyNamesWhatTheUserCanDoAboutLockdown() {
        QCOMPARE(lockdownText(false, catalog),
                 formatStyledText(u"Turn on Mullvad, or turn off <a>Lockdown mode</a>, to unblock "
                                  "the internet."_s,
                                  {}));
        QCOMPARE(lockdownText(true, catalog),
                 formatStyledText(u"Turn off <a>Lockdown mode</a>, or log in and turn on Mullvad, "
                                  "to unblock the internet."_s,
                                  {}));
        AppNoticeInput input{.tunnel = {.phase = tunnel::Phase::Disconnecting}};
        QVERIFY(!appNotice(input, catalog));
        input.settings.lockdownMode = true;
        QCOMPARE(appNotice(input, catalog)->link.route, Route::AutoConnect);
        input.settings.splitTunnel = {.enabled = true, .apps = {u"/opt/app"_s}};
        QVERIFY(appNotice(input, catalog)->text.contains(u"excluded with split tunneling"));
    }

    void onlyABetaUpdateCanBeClosed() {
        AppNoticeInput input;
        input.versionInfo.suggested = versions::Upgrade{.version = u"2027.1"_s};
        input.updateDismissedForVersion = u"2027.1"_s;
        QCOMPARE(titleOf(input), u"UPDATE AVAILABLE"_s);
        QCOMPARE(appNotice(input, catalog)->sideAction, NoticeSideAction::Nothing);
        input.versionInfo.suggested->version = u"2027.1-beta2"_s;
        const auto beta = appNotice(input, catalog);
        QCOMPARE(beta->title, u"BETA UPDATE AVAILABLE"_s);
        QCOMPARE(beta->closing, NoticeClosing::Update);
        QVERIFY(beta->text.startsWith(u"Try out the newest beta version (2027.1-beta2). <a "));
        QCOMPARE(beta->link.url, downloadPage);
        input.updateDismissedForVersion = u"2027.1-beta2"_s;
        QVERIFY(!appNotice(input, catalog));
    }

    void neverReadsANameAsMarkup() {
        AppNoticeInput input;
        input.newDevice = u"<b>mole</b>"_s;
        QVERIFY(!appNotice(input, catalog)->text.contains(u"<b>mole"));
    }

    void explainsEveryError_data() {
        QTest::addColumn<tunnel::ErrorCause>("cause");
        QTest::addColumn<QString>("start");
        using enum tunnel::ErrorCause;
        QTest::newRow("login") << AuthFailed << u"Unable to authenticate account."_s;
        QTest::newRow("IPv6") << Ipv6Unavailable << u"Could not configure IPv6."_s;
        QTest::newRow("firewall") << SetFirewallPolicyError
                                  << u"Unable to apply firewall rules. Try updating your kernel."_s;
        QTest::newRow("DNS") << SetDnsError << u"Unable to set system DNS server."_s;
        QTest::newRow("start") << StartTunnelError << u"Unable to start tunnel connection."_s;
        QTest::newRow("device") << CreateTunnelDeviceError
                                << u"Unable to start tunnel connection. You can report"_s;
        QTest::newRow("offline") << IsOffline << u"Your device is offline."_s;
        QTest::newRow("apps") << SplitTunnelError
                              << u"Failed to start split tunneling. To unblock network traffic, "
                                 "disable split tunneling."_s;
        QTest::newRow("disk") << NeedFullDiskPermissions << u"Failed to enable split tunneling."_s;
        QTest::newRow("new") << Unknown << u"Unable to start tunnel connection."_s;
    }
    void explainsEveryError() {
        QFETCH(tunnel::ErrorCause, cause);
        QFETCH(QString, start);
        const auto text = tunnelErrorText({.cause = cause}, catalog);
        QVERIFY2(text.startsWith(start), qPrintable(text));
        const bool isFirewall = cause == tunnel::ErrorCause::SetFirewallPolicyError;
        const auto leaking = tunnelErrorText({.cause = cause, .blockingError = generic}, catalog);
        QVERIFY(leaking.startsWith(u"Unable to block all network traffic."));
        QCOMPARE(leaking.contains(u"kernel"), isFirewall);
        const auto withApps = tunnelErrorText({.cause = cause}, true, catalog);
        QCOMPARE(withApps == text, cause == tunnel::ErrorCause::SplitTunnelError);
    }

    void explainsWhatIsWrongWithLoginAndServer() {
        const auto forAccount = [](tunnel::AuthFailure failure) {
            return tunnelErrorText(
                {.cause = tunnel::ErrorCause::AuthFailed, .authFailure = failure}, catalog);
        };
        QVERIFY(forAccount(tunnel::AuthFailure::InvalidAccount).contains(u"invalid account"));
        QVERIFY(forAccount(tunnel::AuthFailure::ExpiredAccount).contains(u"out of time"));
        QVERIFY(forAccount(tunnel::AuthFailure::TooManyConnections).startsWith(u"Too many"));
        const auto forServer = [](tunnel::ParameterError error) {
            return tunnelErrorText(
                {.cause = tunnel::ErrorCause::TunnelParameterError, .parameterError = error},
                catalog);
        };
        using enum tunnel::ParameterError;
        QVERIFY(forServer(NoMatchingRelay).startsWith(u"No servers match"));
        QCOMPARE(forServer(NoMatchingBridgeRelay), forServer(NoMatchingRelay));
        QVERIFY(forServer(CustomTunnelHostResolution).startsWith(u"Unable to resolve host"));
        QVERIFY(forServer(Ipv4Unavailable).startsWith(u"IPv4"));
        QVERIFY(forServer(Ipv6Unavailable).startsWith(u"IPv6"));
    }

    void helpsWithErrorsThatTheUserCanSolve() {
        using enum tunnel::ErrorCause;
        QCOMPARE(
            troubleshootingFor({.cause = SetFirewallPolicyError}, catalog)->steps,
            (QStringList{u"Update your kernel."_s, u"Make sure you have NF tables support."_s}));
        QCOMPARE(troubleshootingFor({.cause = SetDnsError}, catalog)->steps, QStringList());
        QCOMPARE(troubleshootingFor({.cause = CreateTunnelDeviceError, .osError = 4319}, catalog)
                     ->steps.size(),
                 2);
        QVERIFY(tunnelErrorText({.cause = CreateTunnelDeviceError, .osError = 4319}, catalog)
                    .contains(u"VMware"));
        for (const auto cause : {CreateTunnelDeviceError, StartTunnelError, IsOffline, AuthFailed,
                                 SplitTunnelError, NeedFullDiskPermissions})
            QVERIFY(!troubleshootingFor({.cause = cause}, catalog));
        const auto notice = appNotice({.tunnel = errorState(SetFirewallPolicyError)}, catalog);
        QCOMPARE(notice->sideAction, NoticeSideAction::Troubleshoot);
        QCOMPARE(appNotice({.tunnel = errorState(IsOffline)}, catalog)->sign, NoticeSign::Warning);
    }
};

QTEST_APPLESS_MAIN(NoticesTest)
#include "tst_notices.moc"
