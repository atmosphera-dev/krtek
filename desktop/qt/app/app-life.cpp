// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-life.h"

#include <QGuiApplication>

namespace krtek::app {

AppLife::AppLife(Session &session, MainWindow &mainWindow, const AppLifeOptions &options)
    : m_session(session), m_endApp(options.endApp), m_reducedMotion(options.sessionBus),
      m_window(*mainWindow.window(), m_windowState, placementOn(QGuiApplication::platformName())),
      m_tray(session.catalog, session.preferences, session.service, session.account, session.home,
             session.connection, options.sessionBus),
      m_notifier(session.catalog, session.preferences, session.service, session.account,
                 session.connection, session.versions, session.links, options.sessionBus,
                 [this] { return m_window.isVisible(); }),
      m_sleep(options.systemBus),
      m_quitKey(QKeySequence(Qt::CTRL | Qt::Key_Q), mainWindow.window()) {
    // Closing the window only hides it.
    QGuiApplication::setQuitOnLastWindowClosed(false);
    connect(&m_reducedMotion, &ReducedMotion::changed, this, [this, &mainWindow] {
        mainWindow.setReducedMotion(m_reducedMotion.isReduced());
        m_tray.setReducedMotion(m_reducedMotion.isReduced());
    });
    connect(&m_tray, &Tray::clicked, &m_window, &WindowController::toggle);
    connect(&m_tray, &Tray::openRequested, &m_window, [this] { m_window.show(); });
    connect(&m_tray, &Tray::quitRequested, this, &AppLife::quitFromTray);
    connect(&m_notifier, &Notifier::dotChanged, &m_tray, &Tray::setDot);
    connect(&m_notifier, &Notifier::openRequested, &m_window, &WindowController::show);
    connect(&m_quitKey, &QShortcut::activated, this, m_endApp);
    connect(&session.service, &service::ServiceState::connected, this, &AppLife::onConnected);
    followWindow(*mainWindow.window());
    followSleep();
}

// Whoever quits has had the chance to read what is new in this version.
AppLife::~AppLife() {
    m_session.versions.markChangesSeen();
}

void AppLife::start(const QString &activationToken) {
    if (opensWindowAtStart(m_session.preferences.values()))
        showWindow(activationToken);
}

void AppLife::followWindow(QWindow &window) {
    connect(&window, &QWindow::activeChanged, &m_notifier, [this, &window] {
        if (window.isActive())
            m_notifier.onWindowActive();
    });
}

// The connection would look lost after the computer has slept. The app leaves it before.
void AppLife::followSleep() {
    connect(&m_sleep, &SleepWatch::fallsAsleep, this, [this] {
        m_session.navigation.popAll();
        m_session.client.close();
    });
    connect(&m_sleep, &SleepWatch::wokeUp, this, [this] { m_session.client.open(); });
}

// Nothing works without an account, so the user has to see that there is none.
void AppLife::onConnected() {
    if (!m_session.account.isLoggedIn())
        m_window.show();
}

// The app also ends if disconnecting failed.
void AppLife::quitFromTray() {
    m_session.connection.disconnectTunnel(tunnel::DisconnectSource::TrayDisconnectQuit)
        .then(this, m_endApp);
}

} // namespace krtek::app
