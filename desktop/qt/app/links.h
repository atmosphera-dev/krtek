// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "daemon-client.h"
#include "parent-window.h"

#include <QDBusConnection>
#include <QUrl>

namespace krtek::app {

// Opens pages of the web in the user's browser. The desktop's portal does that. Without one the program
// `xdg-open` does.
class Links : public QObject {
    Q_OBJECT

public:
    using Fallback = std::function<void(const QUrl &)>;

    Links(service::DaemonClient &client, const QDBusConnection &bus, ClaimWindow claimWindow,
          Fallback fallback = xdgOpen, QObject *parent = nullptr);

    // Finished once the portal has the question, or the program was started instead.
    QFuture<void> open(const QUrl &url);
    // The same, and Mullvad's page then knows the account.
    QFuture<void> openWithLogin(const QUrl &url);

    // In the program that the user has for such files. The portal doesn't take them as links.
    void openFile(const QString &path);

    static void xdgOpen(const QUrl &url);

private:
    service::DaemonClient &m_client;
    QDBusConnection m_bus;
    const ClaimWindow m_claimWindow;
    Fallback m_fallback;
};

} // namespace krtek::app
