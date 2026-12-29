// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/mullvad-access.h"

namespace krtek::home {

Access mullvadAccess(account::Login login, bool outOfTime) {
    switch (login) {
    case account::Login::LoggedIn:
        return outOfTime ? Access::OutOfTime : Access::Ready;
    case account::Login::Revoked:
        return Access::DeviceRemoved;
    case account::Login::LoggedOut:
    case account::Login::Unknown:
        return Access::LoggedOut;
    }
    Q_UNREACHABLE_RETURN(Access::LoggedOut);
}

} // namespace krtek::home
