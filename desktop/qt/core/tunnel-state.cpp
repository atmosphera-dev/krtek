// SPDX-License-Identifier: GPL-3.0-or-later
#include "tunnel-state.h"

using namespace Qt::StringLiterals;

namespace krtek::tunnel {

QString sourceText(DisconnectSource source) {
    switch (source) {
    case DisconnectSource::DisconnectButton:
        return u"desktop gui-disconnect-button"_s;
    case DisconnectSource::ExpiredAccount:
        return u"desktop gui-expired-account"_s;
    case DisconnectSource::LoginUnblock:
        return u"desktop gui-login-unblock"_s;
    case DisconnectSource::DeviceRevoked:
        return u"desktop gui-device-revoked"_s;
    case DisconnectSource::QuitButton:
        return u"desktop gui-quit-button"_s;
    case DisconnectSource::TrayDisconnect:
        return u"desktop tray-disconnect"_s;
    case DisconnectSource::TrayDisconnectQuit:
        return u"desktop tray-disconnect-quit"_s;
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::tunnel
