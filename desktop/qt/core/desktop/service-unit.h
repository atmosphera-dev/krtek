// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>

namespace krtek::desktop {

enum class ServiceUnit {
    Fine, // or on its way, or nobody knows
    Off,  // never turned on, or stopped
    Failing,
};

// From the ActiveState and the NRestarts that systemd shows. By the same rules as the krtek command.
ServiceUnit readServiceUnit(const QByteArray &properties);

} // namespace krtek::desktop
