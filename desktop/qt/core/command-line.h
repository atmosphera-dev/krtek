// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>

namespace krtek {

struct CommandLine {
    bool help = false;
    bool version = false;
    // The socket of the service may belong to somebody else than root, for example in a container.
    bool ignoreSocketUidCheck = false;
    // Only for tests: ends the program once the window has been drawn.
    bool quitAfterLoad = false;
};

// Arguments it does not know are ignored, also --no-sandbox, --disable-gpu and --show-changes, which the
// Electron app had and which are still in some starters.
CommandLine parseCommandLine(const QStringList &arguments);

QString helpText();

} // namespace krtek
