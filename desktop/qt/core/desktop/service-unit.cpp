// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/service-unit.h"

#include <QByteArrayList>

namespace krtek::desktop {

ServiceUnit readServiceUnit(const QByteArray &properties) {
    const auto lines = properties.split('\n');
    const auto value = [&lines](QByteArrayView name) {
        for (const QByteArray &line : lines) {
            if (line.startsWith(name))
                return line.sliced(name.size()).trimmed();
        }
        return QByteArray();
    };
    constexpr int manyRestarts = 3;
    const QByteArray state = value("ActiveState=");
    if (state == "failed" || value("NRestarts=").toInt() >= manyRestarts)
        return ServiceUnit::Failing;
    return state == "inactive" ? ServiceUnit::Off : ServiceUnit::Fine;
}

} // namespace krtek::desktop
