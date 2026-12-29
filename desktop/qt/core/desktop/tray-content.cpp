// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/tray-content.h"

#include "app-info.h"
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

QString withPlace(const Message &text, const Message &textWithPlace, const QString &place,
                  const Catalog &catalog) {
    return place.isEmpty() ? catalog.text(text)
                           : catalog.text(textWithPlace, {{u"location"_s, place}});
}

} // namespace

tunnel::State tunnelForTray(bool hasService, const tunnel::State &last, bool lockdownMode) {
    return hasService ? last
                      : tunnel::State{.phase = Phase::Disconnected, .lockedDown = lockdownMode};
}

int trayFrame(const tunnel::State &tunnel) {
    constexpr int open = 1;
    constexpr int secure = 9;
    constexpr int blocking = 10;
    switch (tunnel.phase) {
    case Phase::Connected:
        return secure;
    case Phase::Connecting:
    case Phase::Disconnecting:
        return blocking;
    case Phase::Error:
        return tunnel.error.blockingError ? open : blocking;
    case Phase::Disconnected:
        return tunnel.lockedDown ? blocking : open;
    case Phase::Unknown:
        break;
    }
    return open;
}

QString trayIconFile(int frame, bool monochrome, bool dot) {
    return u"lock-%1%2%3.png"_s.arg(QString::number(frame), monochrome ? u"_white"_s : QString(),
                                    dot ? u"_notification"_s : QString());
}

QString trayTooltip(const TrayState &state, const Catalog &catalog) {
    if (!state.hasService)
        return catalog.text(
            translatable("tray-icon-context-menu", "Disconnected from system service"));
    const QString place = placeText(state.tunnel.relay, catalog);
    switch (state.tunnel.phase) {
    case Phase::Disconnected:
        return catalog.text(translatable("", "Disconnected"));
    case Phase::Disconnecting:
        return catalog.text(translatable("", "Disconnecting"));
    case Phase::Connecting:
        return withPlace(translatable("", "Connecting"),
                         translatable("tray-icon-tooltip", "Connecting. %(location)s"), place,
                         catalog);
    case Phase::Connected:
        return withPlace(translatable("", "Connected"),
                         translatable("tray-icon-tooltip", "Connected. %(location)s"), place,
                         catalog);
    case Phase::Error:
    case Phase::Unknown:
        break;
    }
    return productName();
}

QList<TrayMenuItem> trayMenu(const TrayState &state, const Catalog &catalog) {
    const Phase phase = state.tunnel.phase;
    return {
        {TrayAction::Open,
         catalog.text(translatable("tray-icon-context-menu", "Open %(mullvadVpn)s"),
                      {{u"mullvadVpn"_s, productName()}})},
        {},
        {TrayAction::Connect, catalog.text(translatable("", "Connect")),
         home::canConnect(state.hasService, state.loggedIn, phase)},
        {TrayAction::Reconnect, catalog.text(translatable("", "Reconnect")),
         home::canReconnect(state.hasService, state.loggedIn, phase)},
        {TrayAction::Disconnect, catalog.text(translatable("", "Disconnect")),
         home::canDisconnect(state.hasService, phase)},
        {},
        {TrayAction::Quit, phase == Phase::Disconnected
                               ? catalog.text(translatable("", "Quit"))
                               : catalog.text(translatable("", "Disconnect & quit"))},
    };
}

} // namespace krtek::desktop
