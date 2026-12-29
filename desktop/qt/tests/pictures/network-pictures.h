// SPDX-License-Identifier: GPL-3.0-or-later
// The pages of private networks and tools in all their states. The names are those of the pictures of the
// Electron app.
#pragma once

#include "network-app.h"

#include <QTemporaryDir>

struct NetworkPicture {
    QString name;
    QString scene;
    // The way there, as a user goes it, and what the service does meanwhile.
    std::function<void(NetworkApp &)> steps;
    // More than one picture if it is longer than the window.
    bool isLong = false;
};

const QList<NetworkPicture> &networkPictures();

// Stands in for `ping`, always with the same times. 10.8.0.99 gives no reply, 10.8.0.98 can't be reached,
// and 10.8.0.97 replies twice.
class PingForPictures {
public:
    PingForPictures();
    QString program() const { return m_folder.filePath(QStringLiteral("ping")); }

private:
    QTemporaryDir m_folder;
};
