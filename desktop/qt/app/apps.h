// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/app-list.h"
#include "desktop/app-starter.h"

namespace krtek::app {

// The apps of this computer, and starting them outside of the tunnel.
class Apps {
public:
    struct Options {
        std::function<QList<desktop::App>(const QString &language)> read = &desktop::installedApps;
        QString excludeProgram = QStringLiteral("krtek-exclude");
        // An app that is still there after this time has started.
        std::chrono::milliseconds startTime = std::chrono::milliseconds(200);
    };
    explicit Apps(const Options &options);

    // In the background, because there can be many.
    QFuture<QList<desktop::App>> read(const QString &language) const;
    // False if it could not be started.
    QFuture<bool> start(const QStringList &command) { return m_starter.start(command); }

private:
    const Options m_options;
    desktop::AppStarter m_starter;
};

} // namespace krtek::app
