// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "home/home-state.h"
#include "settings-state.h"

namespace krtek::home {

// Everything that the main page shows. It always has the same seven rows, and what doesn't apply is
// off, so nothing moves when a state changes.
struct MainPage {
    Q_GADGET
    Q_PROPERTY(QString mullvadStatus MEMBER mullvadStatus)
    Q_PROPERTY(krtek::home::Tone mullvadTone MEMBER mullvadTone)
    Q_PROPERTY(bool mullvadOn MEMBER mullvadOn)
    Q_PROPERTY(bool canSwitchMullvad MEMBER canSwitchMullvad)
    Q_PROPERTY(bool showsLogIn MEMBER showsLogIn)
    Q_PROPERTY(QString locationTitle MEMBER locationTitle)
    Q_PROPERTY(QString locationSubtitle MEMBER locationSubtitle)
    Q_PROPERTY(QString locationValue MEMBER locationValue)
    Q_PROPERTY(QString locationName MEMBER locationName)
    Q_PROPERTY(bool canOpenLocation MEMBER canOpenLocation)
    Q_PROPERTY(bool isLive MEMBER isLive)
    Q_PROPERTY(QString features MEMBER features)
    Q_PROPERTY(QString wireGuardStatus MEMBER wireGuardStatus)
    Q_PROPERTY(krtek::home::Tone wireGuardTone MEMBER wireGuardTone)
    Q_PROPERTY(bool wireGuardOn MEMBER wireGuardOn)
    Q_PROPERTY(bool canSwitchWireGuard MEMBER canSwitchWireGuard)
    Q_PROPERTY(bool hasTunnel MEMBER hasTunnel)
    Q_PROPERTY(QString routedRanges MEMBER routedRanges)

public:
    QString mullvadStatus{};
    Tone mullvadTone = Tone::Negative;
    bool mullvadOn = false;
    bool canSwitchMullvad = false;
    // The second row: "Log in", or the location.
    bool showsLogIn = false;
    QString locationTitle{};
    QString locationSubtitle{};
    QString locationValue{};
    QString locationName{}; // for screen readers
    bool canOpenLocation = false;
    // Whether Reconnect, Active features and Connection details have something to act on.
    bool isLive = false;
    QString features{};
    QString wireGuardStatus{};
    Tone wireGuardTone = Tone::Negative;
    bool wireGuardOn = false;
    bool canSwitchWireGuard = false;
    // The last row: the ranges of the tunnel, or the way to add one.
    bool hasTunnel = false;
    QString routedRanges{};

    bool operator==(const MainPage &) const = default;
};

struct MainPageInput {
    HomeState state{};
    tunnel::State tunnel{};
    std::optional<tunnel::Location> place{};
    settings::Settings settings{};
    QList<relays::Country> countries{};
    std::optional<networks::Tunnel> wireGuard{};
    std::optional<networks::TunnelStatus> wireGuardStatus{};
    bool canSwitchWireGuard = false;
};

MainPage mainPage(const MainPageInput &input, const Catalog &catalog);

} // namespace krtek::home
