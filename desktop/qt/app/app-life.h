// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "main-window.h"
#include "notifier.h"
#include "reduced-motion.h"
#include "sleep-watch.h"
#include "tray.h"
#include "window-controller.h"

#include <QShortcut>

namespace krtek::app {

struct AppLifeOptions {
    QDBusConnection sessionBus = QDBusConnection::sessionBus();
    QDBusConnection systemBus = QDBusConnection::systemBus();
    std::function<void()> endApp = &QCoreApplication::quit;
};

// The app between its start and its end. Most of that time its window is closed: then the tray and the
// notifications are there.
class AppLife : public QObject {
    Q_OBJECT

public:
    AppLife(Session &session, MainWindow &mainWindow, const AppLifeOptions &options = {});
    ~AppLife() override;

    // Opens the window, unless the user wants the app to start without it.
    void start(const QString &activationToken);
    void showWindow(const QString &activationToken) { m_window.show(activationToken); }

private:
    void followWindow(QWindow &window);
    void followSleep();
    void onConnected();
    // "Disconnect & quit" in the tray. WireGuard stays on.
    void quitFromTray();

    Session &m_session;
    const std::function<void()> m_endApp;
    ReducedMotion m_reducedMotion;
    WindowStateStore m_windowState;
    WindowController m_window;
    Tray m_tray;
    Notifier m_notifier;
    SleepWatch m_sleep;
    QShortcut m_quitKey;
};

} // namespace krtek::app
