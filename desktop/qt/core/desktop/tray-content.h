// SPDX-License-Identifier: GPL-3.0-or-later
// What the icon in the tray shows and offers. It is only about Mullvad.
#pragma once

#include "catalog.h"
#include "tunnel-state.h"

namespace krtek::desktop {

struct TrayState {
    bool hasService = false;
    bool loggedIn = false;
    // Without a service: disconnected.
    tunnel::State tunnel{.phase = tunnel::Phase::Disconnected};
};

// Without a service nobody knows what the tunnel does, but lockdown mode still blocks.
tunnel::State tunnelForTray(bool hasService, const tunnel::State &last, bool lockdownMode);

// The last of the pictures that the lock goes through: 1 is open, 9 closed and green, 10 closed
// and red.
int trayFrame(const tunnel::State &tunnel);
// The name of a picture, without its folder.
QString trayIconFile(int frame, bool monochrome, bool dot);

QString trayTooltip(const TrayState &state, const Catalog &catalog);

enum class TrayAction { Separator, Open, Connect, Reconnect, Disconnect, Quit };

struct TrayMenuItem {
    TrayAction action = TrayAction::Separator;
    QString text{};
    bool enabled = true;

    bool operator==(const TrayMenuItem &) const = default;
};

// Always the same items in the same order.
QList<TrayMenuItem> trayMenu(const TrayState &state, const Catalog &catalog);

} // namespace krtek::desktop
