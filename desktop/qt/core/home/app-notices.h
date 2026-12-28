// SPDX-License-Identifier: GPL-3.0-or-later
// What the app itself has to say, besides the notices about the state of the connections. Those about
// upgrades that the app makes by itself exist only on macOS and Windows.
#pragma once

#include "catalog.h"
#include "home/notice-content.h"
#include "settings-state.h"
#include "version-info.h"

#include <QDateTime>

namespace krtek::home {

inline const QString downloadPage =
    QStringLiteral("https://github.com/atmosphera-dev/krtek/releases");
inline const QString purchasePage = QStringLiteral("https://mullvad.net/account/");

struct AppNoticeInput {
    tunnel::State tunnel{};
    settings::Settings settings{};
    QList<relays::PortRange> portRanges{};
    bool splitTunnelSupported = false;
    bool loggedOut = true;
    // With a login, once it is known.
    std::optional<QDateTime> expiry{};
    QDateTime now{};
    // The name of a device that was just made, until the user has closed the notice about it.
    QString newDevice{};

    // Of this app, and whether the service has the same one.
    QString version{};
    bool consistent = true;
    versions::VersionInfo versionInfo{};
    QString updateDismissedForVersion{};
    // The changes in this version, unless the user has seen them.
    bool hasUnseenChanges = false;
};

// The first one that applies, as a notice in a box.
std::optional<NoticeContent> appNotice(const AppNoticeInput &input, const Catalog &catalog);

// Android has the same texts. Mullvad can only be turned on with a login.
QString lockdownText(bool loggedOut, const Catalog &catalog);

} // namespace krtek::home
