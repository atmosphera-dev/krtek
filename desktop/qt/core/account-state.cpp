// SPDX-License-Identifier: GPL-3.0-or-later
#include "account-state.h"

using namespace Qt::StringLiterals;

namespace krtek::account {

QString sourceText(LogoutSource source) {
    switch (source) {
    case LogoutSource::LogoutButton:
        return u"desktop gui-logout-button"_s;
    case LogoutSource::DeviceRevoked:
        return u"desktop gui-device-revoked"_s;
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::account
