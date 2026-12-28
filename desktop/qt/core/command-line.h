// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>

namespace krtek {

struct CommandLine {
    bool help = false;
    bool version = false;
    // Only for tests: ends the program once the window has been drawn.
    bool quitAfterLoad = false;
};

// Arguments it does not know are ignored.
CommandLine parseCommandLine(const QStringList &arguments);

QString helpText();

} // namespace krtek
