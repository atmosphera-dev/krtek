// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/notification-texts.h"

#include "home/app-notices.h"
#include "home/home-texts.h"
#include "home/tunnel-error-texts.h"
#include "time-left.h"

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

using tunnel::Phase;

QString serverName(const tunnel::State &state) {
    return state.relay && state.relay->location ? state.relay->location->hostname : QString();
}

Notification aboutTunnel(const QString &text, Severity severity = Severity::Info) {
    return {.subject = Subject::Tunnel, .severity = severity, .text = text};
}

} // namespace

std::optional<Notification> tunnelNotification(const tunnel::State &state, bool hasExcludedApps,
                                               bool blocks, const Catalog &catalog) {
    const QString server = serverName(state);
    const TextArguments place{{u"location"_s, server}};
    switch (state.phase) {
    case Phase::Connecting: {
        auto connecting = aboutTunnel(
            server.isEmpty()
                ? catalog.text(translatable("notifications", "Connecting"))
                : catalog.text(translatable("notifications", "Connecting to %(location)s"), place));
        connecting.waits = true;
        return connecting;
    }
    case Phase::Connected:
        return aboutTunnel(
            server.isEmpty()
                ? catalog.text(translatable("notifications", "Connected"))
                : catalog.text(translatable("notifications", "Connected to %(location)s"), place));
    case Phase::Disconnected:
        if (state.lockedDown)
            return {};
        return aboutTunnel(
            catalog.text(translatable("notifications", "Disconnected and unsecure")));
    case Phase::Error:
        if (!blocks && !state.error.blockingError)
            return {};
        return aboutTunnel(home::tunnelErrorText(state.error, hasExcludedApps, catalog),
                           state.error.blockingError ? Severity::High : Severity::Low);
    case Phase::Disconnecting:
    case Phase::Unknown:
        break;
    }
    return {};
}

Notification contactLostNotification(const Catalog &catalog) {
    return aboutTunnel(
        catalog.text(translatable("notifications",
                                  "Connection might be unsecured. App lost contact with system "
                                  "service, please troubleshoot.")),
        Severity::High);
}

Notification unprotectedNotification(const Catalog &catalog) {
    return {.subject = Subject::Ranges,
            .severity = Severity::High,
            .text = catalog.text(translatable("notifications",
                                              "Private ranges are not protected. The system "
                                              "refused Krtek’s firewall rules."))};
}

Notification tableNotification(networks::MullvadTableProblem problem, const Catalog &catalog) {
    return {.subject = Subject::Firewall,
            .severity = Severity::High,
            .text = home::tableProblemText(problem, catalog)};
}

Notification outOfSyncNotification(const Catalog &catalog) {
    return {.subject = Subject::OutOfSync,
            .severity = Severity::High,
            .text = catalog.text(
                translatable("notifications", "App is out of sync. Please quit and restart.")),
            .once = true};
}

Notification timeOverNotification(const Catalog &catalog) {
    return {.subject = Subject::AccountTime,
            .severity = Severity::High,
            .text = catalog.text(translatable("notifications", "Account is out of time")),
            .once = true,
            .link = NotificationLink{home::purchasePage, true}};
}

Notification timeNotification(const QDateTime &expiry, const QDateTime &now,
                              const Catalog &catalog) {
    return {.subject = Subject::AccountTime,
            .severity = Severity::Medium,
            .text = catalog.text(
                translatable("notifications",
                             "Account credit expires in %(duration)s. Buy more credit."),
                {{u"duration"_s, timeText(now, expiry, catalog)}}),
            .link = NotificationLink{home::purchasePage, true}};
}

std::optional<Notification> versionNotification(const versions::VersionInfo &info, bool consistent,
                                                const Catalog &catalog) {
    Notification notification{.subject = Subject::NewVersion,
                              .once = true,
                              .link = NotificationLink{home::downloadPage, false}};
    if (consistent && !info.supported) {
        notification.severity = Severity::High;
        notification.text = catalog.text(
            translatable("notifications", "Your privacy might be at risk with this unsupported app "
                                          "version. Please update now."));
        return notification;
    }
    if (!info.suggested || info.suggested->version.isEmpty())
        return {};
    notification.severity = Severity::Medium;
    notification.text =
        versions::isBeta(info.suggested->version)
            ? catalog.text(translatable("notifications",
                                        "Beta update available. Try out the newest beta version "
                                        "(%(version)s)."),
                           {{u"version"_s, info.suggested->version}})
            : catalog.text(translatable("notifications", "Update available. Install the latest "
                                                         "app version to stay up to date"));
    return notification;
}

} // namespace krtek::desktop
