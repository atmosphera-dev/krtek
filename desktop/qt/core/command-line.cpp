// SPDX-License-Identifier: GPL-3.0-or-later
#include "command-line.h"

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

// One line of the help: the flags, and the description in the same column for all options.
QString formatOption(const QString &description, const QStringList &flags) {
    return u"    "_s + flags.join(u", "_s).leftJustified(20) + description;
}

} // namespace

CommandLine parseCommandLine(const QStringList &arguments) {
    return {
        .help = arguments.contains("--help"_L1) || arguments.contains("-h"_L1),
        .version = arguments.contains("--version"_L1),
        .ignoreSocketUidCheck = arguments.contains("--ignore-socket-uid-check"_L1),
        .quitAfterLoad = arguments.contains("--quit-after-load"_L1),
    };
}

QString helpText() {
    const QStringList lines{
        u"Krtek"_s,
        u"Graphical interface for managing the Krtek daemon"_s,
        QString(),
        u"OPTIONS:"_s,
        formatOption(u"Print this help text"_s, {u"--help"_s, u"-h"_s}),
        formatOption(u"Print the app version"_s, {u"--version"_s}),
    };
    return lines.join(u'\n');
}

} // namespace krtek
