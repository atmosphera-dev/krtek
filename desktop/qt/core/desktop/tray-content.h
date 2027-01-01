// SPDX-License-Identifier: GPL-3.0-or-later
// What the icon in the tray says and offers. Its picture is the mole of the window, see home::hero().
#pragma once

#include "home/frame.h"
#include "tunnel-state.h"

namespace krtek::desktop {

struct TrayState {
    // Both connections, and whether anything is known about them.
    home::HomeState home{};
    bool loggedIn = false;
    // Mullvad. Without a service: disconnected.
    tunnel::State tunnel{.phase = tunnel::Phase::Disconnected};
};

// Without a service nobody knows what the tunnel does, but lockdown mode still blocks.
tunnel::State tunnelForTray(bool hasService, const tunnel::State &last, bool lockdownMode);

// Without colors the mole has a lock, which goes through ten pictures: 1 is open, when nothing is
// connected, 9 closed, when something is, and 10 the one for everything that blocks or is on its way.
int lockFrame(const TrayState &state);
// The name of such a picture, without its folder.
QString lockFile(int frame, bool dot);

// The headline of the window, which connections it is about, and where Mullvad's server is.
QString trayTooltip(const TrayState &state, const Catalog &catalog);

enum class TrayAction { Separator, Open, Connect, Reconnect, Disconnect, Quit };

struct TrayMenuItem {
    TrayAction action = TrayAction::Separator;
    QString text{};
    bool enabled = true;

    bool operator==(const TrayMenuItem &) const = default;
};

// About Mullvad only. Always the same items in the same order.
QList<TrayMenuItem> trayMenu(const TrayState &state, const Catalog &catalog);

} // namespace krtek::desktop
