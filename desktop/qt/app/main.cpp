// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-info.h"
#include "run-app.h"

#include <QTextStream>

int main(int argc, char **argv) {
    QStringList arguments;
    for (int i = 1; i < argc; ++i)
        arguments << QString::fromLocal8Bit(argv[i]);
    const auto commandLine = krtek::parseCommandLine(arguments);

    if (commandLine.help || commandLine.version) {
        QTextStream(stdout) << (commandLine.help ? krtek::helpText() : krtek::productVersion())
                            << Qt::endl;
        return 0;
    }
    return krtek::app::runApp(argc, argv, commandLine);
}
