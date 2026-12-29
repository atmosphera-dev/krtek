// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/app-notices.h"

#include "capital-letters.h"
#include "home/home-texts.h"
#include "home/tunnel-error-texts.h"
#include "time-left.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::home {
namespace {

using Notice = std::optional<NoticeContent>;

NoticeContent notice(NoticeSign sign, const QString &title, const QString &text) {
    return {.shape = NoticeShape::Box,
            .sign = sign,
            .title = title,
            .titleLines = 2,
            .text = text,
            .textLines = 5};
}

void makeClosable(NoticeContent &notice, NoticeClosing closing, const Catalog &catalog) {
    notice.sideAction = NoticeSideAction::Close;
    notice.sideActionText = catalog.text(translatable("accessibility", "Close notification"));
    notice.closing = closing;
}

// All of the second sentence is a link.
QString withLink(const QString &sentence, const QString &link) {
    const QString marked = u"<a>%(link)s</a>"_s;
    return (sentence.isEmpty() ? QString() : formatStyledText(sentence, {}) + u' ') +
           formatStyledText(marked, {{u"link"_s, link}});
}

// The sign after a link that opens the browser.
QString withBrowserSign(const QString &text) {
    return text + u"&nbsp;<img src=\"qrc:/krtek/icons/icon-external.svg\" width=\"14\" "
                  "height=\"14\" align=\"middle\">"_s;
}

QString blockingTitle(const Catalog &catalog) {
    return catalog.text(translatable("in-app-notifications", "BLOCKING INTERNET"));
}

bool hasExcludedApps(const AppNoticeInput &input) {
    return input.settings.splitTunnel.enabled && !input.settings.splitTunnel.apps.isEmpty();
}

Notice unsupportedPort(const AppNoticeInput &input, const Catalog &catalog) {
    const uint port = input.settings.obfuscation.wireGuardPort;
    const bool isOffered =
        port == 0 || std::ranges::any_of(input.portRanges, [port](const relays::PortRange &range) {
            return port >= range.first && port <= range.last;
        });
    // When blocking has failed, the warning about that has to be shown instead.
    if (input.tunnel.phase != tunnel::Phase::Error || input.tunnel.error.blockingError || isOffered)
        return {};
    auto shown = notice(NoticeSign::Bad, blockingTitle(catalog),
                        catalog.styled(translatable("in-app-notifications",
                                                    "The selected %(wireGuard)s port is not "
                                                    "supported, please <a>change it under Mullvad "
                                                    "settings.</a>"),
                                       {{u"wireGuard"_s, wireGuardName}}));
    shown.marked = true;
    shown.linkName =
        catalog.text(translatable("accessibility",
                                  "Go to anti-censorship settings to change %(wireGuard)s port"),
                     {{u"wireGuard"_s, wireGuardName}});
    shown.link.route = Route::AntiCensorship;
    return shown;
}

Notice tunnelError(const AppNoticeInput &input, const Catalog &catalog) {
    if (input.tunnel.phase != tunnel::Phase::Error)
        return {};
    const auto &error = input.tunnel.error;
    const QString leaking =
        catalog.text(translatable("in-app-notifications", "NETWORK TRAFFIC MIGHT BE LEAKING"));
    auto shown = notice(
        error.cause == tunnel::ErrorCause::IsOffline ? NoticeSign::Warning : NoticeSign::Bad,
        error.blockingError ? leaking : blockingTitle(catalog),
        tunnelErrorText(error, hasExcludedApps(input) && input.splitTunnelSupported, catalog));
    if (const auto troubleshooting = troubleshootingFor(error, catalog)) {
        shown.sideAction = NoticeSideAction::Troubleshoot;
        shown.sideActionText = catalog.text(translatable("", "Troubleshoot"));
        shown.troubleshooting = *troubleshooting;
    }
    return shown;
}

Notice lockdown(const AppNoticeInput &input, const Catalog &catalog) {
    const bool willBlock =
        input.tunnel.phase == tunnel::Phase::Disconnecting && input.settings.lockdownMode;
    const bool blocks =
        input.tunnel.phase == tunnel::Phase::Disconnected && input.tunnel.lockedDown;
    if (!willBlock && !blocks)
        return {};
    auto shown =
        notice(NoticeSign::Warning, blockingTitle(catalog), lockdownText(input.loggedOut, catalog));
    if (hasExcludedApps(input))
        shown.text += u' ' + formatStyledText(excludedAppsText(catalog), {});
    shown.marked = true;
    shown.link.route = Route::AutoConnect;
    return shown;
}

Notice inconsistentVersion(const AppNoticeInput &input, const Catalog &catalog) {
    if (input.consistent)
        return {};
    return notice(
        NoticeSign::Bad, catalog.text(translatable("in-app-notifications", "APP IS OUT OF SYNC")),
        catalog.text(translatable("in-app-notifications", "Please quit and restart the app.")));
}

Notice unsupportedVersion(const AppNoticeInput &input, const Catalog &catalog) {
    if (!input.consistent || input.versionInfo.supported)
        return {};
    auto shown = notice(
        NoticeSign::Bad, catalog.text(translatable("in-app-notifications", "UNSUPPORTED VERSION")),
        withLink(
            catalog.text(translatable("notifications", "Your privacy might be at risk with this "
                                                       "unsupported app version.")),
            catalog.text(translatable("notifications", "Please click here to update now"))));
    shown.marked = true;
    shown.text = withBrowserSign(shown.text);
    shown.link.url = downloadPage;
    return shown;
}

Notice closeToExpiry(const AppNoticeInput &input, const Catalog &catalog) {
    if (!input.expiry || !isCloseToExpiry(*input.expiry, input.now))
        return {};
    auto shown =
        notice(NoticeSign::Warning,
               catalog.text(translatable("in-app-notifications", "ACCOUNT CREDIT EXPIRES SOON")),
               catalog.text(translatable("in-app-notifications", "%(duration)s. Buy more credit."),
                            {{u"duration"_s, timeText(input.now, *input.expiry, catalog,
                                                      {.left = true, .capital = true})}}));
    shown.sideAction = NoticeSideAction::OpenLink;
    shown.sideActionText = catalog.text(translatable("", "Open URL"));
    shown.link = {.url = purchasePage, .withLogin = true};
    return shown;
}

Notice newDevice(const AppNoticeInput &input, const Catalog &catalog) {
    if (input.newDevice.isEmpty())
        return {};
    auto shown = notice(
        NoticeSign::Good, catalog.text(translatable("in-app-notifications", "NEW DEVICE CREATED")),
        catalog.styled(translatable("in-app-notifications",
                                    "This device is now named <em>%(deviceName)s</em>. See "
                                    "more under <a>Manage devices</a> in Account."),
                       {{u"deviceName"_s, deviceNameText(input.newDevice)}}));
    shown.marked = true;
    shown.link.route = Route::ManageDevices;
    makeClosable(shown, NoticeClosing::NewDevice, catalog);
    return shown;
}

Notice newVersion(const AppNoticeInput &input, const Catalog &catalog) {
    if (!input.hasUnseenChanges)
        return {};
    auto shown = notice(NoticeSign::Good,
                        catalog.text(translatable("in-app-notifications", "NEW VERSION INSTALLED")),
                        withLink({}, catalog.text(translatable("in-app-notifications",
                                                               "Click here to see what’s new."))));
    shown.marked = true;
    shown.linkName = catalog.text(
        translatable("accessibility", "New version installed, click here to see the changelog"));
    shown.link = {.route = Route::Changelog, .closes = true};
    makeClosable(shown, NoticeClosing::NewVersion, catalog);
    return shown;
}

Notice updateAvailable(const AppNoticeInput &input, const Catalog &catalog) {
    if (!input.versionInfo.suggested || input.versionInfo.suggested->version.isEmpty())
        return {};
    const QString version = input.versionInfo.suggested->version;
    const bool beta = versions::isBeta(version);
    if (beta && version == input.updateDismissedForVersion)
        return {};
    const QString what =
        beta ? catalog.text(translatable("in-app-notifications",
                                         "Try out the newest beta version (%(version)s)."),
                            {{u"version"_s, version}})
             : catalog.text(translatable("in-app-notifications",
                                         "Install the latest app version to stay up to date."));
    auto shown = notice(
        NoticeSign::Warning,
        beta ? catalog.text(translatable("in-app-notifications", "BETA UPDATE AVAILABLE"))
             : catalog.text(translatable("in-app-notifications", "UPDATE AVAILABLE")),
        withLink(what, catalog.text(translatable("in-app-notifications", "Click here to update"))));
    shown.marked = true;
    shown.linkName =
        catalog.text(translatable("accessibility", "New version available, click here to go to "
                                                   "download page, opens externally"));
    shown.text = withBrowserSign(shown.text);
    shown.link.url = downloadPage;
    if (beta)
        makeClosable(shown, NoticeClosing::Update, catalog);
    return shown;
}

} // namespace

std::optional<NoticeContent> appNotice(const AppNoticeInput &input, const Catalog &catalog) {
    // The most important one first.
    for (const auto find :
         {unsupportedPort, tunnelError, lockdown, inconsistentVersion, unsupportedVersion,
          closeToExpiry, newDevice, newVersion, updateAvailable}) {
        if (const auto found = find(input, catalog))
            return found;
    }
    return {};
}

QString lockdownText(bool loggedOut, const Catalog &catalog) {
    const TextArguments name{{u"lockdownModeSettingName"_s,
                              catalog.text(translatable("vpn-settings-view", "Lockdown mode"))}};
    if (loggedOut)
        return catalog.styled(translatable("in-app-notifications",
                                           "Turn off <a>%(lockdownModeSettingName)s</a>, or log in "
                                           "and turn on Mullvad, to unblock the internet."),
                              name);
    return catalog.styled(translatable("in-app-notifications",
                                       "Turn on Mullvad, or turn off "
                                       "<a>%(lockdownModeSettingName)s</a>, to unblock the "
                                       "internet."),
                          name);
}

} // namespace krtek::home
