// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/tray-content.h"

#include "app-info.h"
#include "home/home-texts.h"
#include "home/tunnel-prediction.h"

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

using tunnel::Phase;

// "Gothenburg, Sweden". Empty if nobody knows.
QString placeText(const std::optional<tunnel::Relay> &relay, const Catalog &catalog) {
    if (!relay || !relay->location || relay->location->country.isEmpty())
        return {};
    const QString country = catalog.location(relay->location->country);
    if (relay->location->city.isEmpty())
        return country;
    return catalog.text(
        translatable("tray-icon-tooltip", "%(city)s, %(country)s"),
        {{u"city"_s, catalog.location(relay->location->city)}, {u"country"_s, country}});
}

} // namespace

tunnel::State tunnelForTray(bool hasService, const tunnel::State &last, bool lockdownMode) {
    return hasService ? last
                      : tunnel::State{.phase = Phase::Disconnected, .lockedDown = lockdownMode};
}

int lockFrame(const TrayState &state) {
    using home::Status;
    constexpr int open = 1;
    constexpr int closed = 9;
    constexpr int blocking = 10;
    const int whenOff = state.tunnel.lockedDown ? blocking : open;
    if (!state.home.known)
        return whenOff;
    switch (home::headline(state.home.mullvad, state.home.wireGuard, state.home.unprotected)) {
    case Status::Connected:
        return closed;
    case Status::Connecting:
    case Status::Disconnecting:
    case Status::Blocking:
    case Status::Blocked:
        return blocking;
    case Status::Error:
        return open;
    case Status::Disconnected:
    case Status::WaitingForMullvad:
    case Status::WaitingForNetwork:
    case Status::Paused:
    case Status::Unprotected:
        break;
    }
    return whenOff;
}

QString lockFile(int frame, bool dot) {
    return u"lock-%1_white%2.png"_s.arg(QString::number(frame),
                                        dot ? u"_notification"_s : QString());
}

QString trayTooltip(const TrayState &state, const Catalog &catalog) {
    const auto &home = state.home;
    if (!home.known)
        return catalog.text(
            translatable("tray-icon-context-menu", "Disconnected from system service"));
    QStringList parts{
        home::statusText(home::headline(home.mullvad, home.wireGuard, home.unprotected), catalog),
        home::namesText(home::connectionNames(home.mullvad, home.wireGuard)),
        placeText(state.tunnel.relay, catalog)};
    parts.removeAll(QString());
    return parts.join(u" - "_s);
}

QList<TrayMenuItem> trayMenu(const TrayState &state, const Catalog &catalog) {
    const Phase phase = state.tunnel.phase;
    return {
        {TrayAction::Open,
         catalog.text(translatable("tray-icon-context-menu", "Open %(mullvadVpn)s"),
                      {{u"mullvadVpn"_s, productName()}})},
        {},
        {TrayAction::Connect, catalog.text(translatable("", "Connect")),
         home::canConnect(state.home.known, state.loggedIn, phase)},
        {TrayAction::Reconnect, catalog.text(translatable("", "Reconnect")),
         home::canReconnect(state.home.known, state.loggedIn, phase)},
        {TrayAction::Disconnect, catalog.text(translatable("", "Disconnect")),
         home::canDisconnect(state.home.known, phase)},
        {},
        {TrayAction::Quit, phase == Phase::Disconnected
                               ? catalog.text(translatable("", "Quit"))
                               : catalog.text(translatable("", "Disconnect & quit"))},
    };
}

} // namespace krtek::desktop
