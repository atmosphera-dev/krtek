// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "command-line.h"

class QQmlApplicationEngine;
class QQuickWindow;

namespace krtek::app {

// Not shown yet. Null if the window can't be created.
QQuickWindow *openWindow(QQmlApplicationEngine &engine);

// Runs until the app is closed and returns the exit code of the program.
int runApp(int &argc, char **argv, const CommandLine &commandLine);

} // namespace krtek::app
