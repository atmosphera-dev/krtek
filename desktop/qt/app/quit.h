// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "connection.h"
#include "policy-saver.h"

#include <QCoreApplication>

namespace krtek::app {

// The ways in which the user ends the app.
class Quit : public QObject {
    Q_OBJECT

public:
    using EndApp = std::function<void()>;

    Quit(const service::ServiceState &service, Connection &connection, PolicySaver &saver,
         EndApp endApp, QObject *parent = nullptr);

    bool disconnects() const;
    bool isPossible() const;
    // "Disconnect & quit" in the settings. It turns off both connections: the service would keep WireGuard
    // on by itself. The app stays open when that fails, because the button would have promised something
    // that didn't happen.
    void start();
    // "Disconnect & quit" in the tray, whose menu is about Mullvad. WireGuard stays on.
    void startFromTray();
    // Only the app ends, and every connection stays.
    void endApp() { m_endApp(); }
    // Why it stayed open.
    const networks::MaybeProblem &problem() const { return m_problem; }

signals:
    void changed();

private:
    bool hasService() const;
    bool isWireGuardOn() const;
    void turnOffWireGuard();
    void disconnectAndEnd(tunnel::DisconnectSource source);
    void setQuitting(bool isQuitting, const networks::MaybeProblem &problem);

    const service::ServiceState &m_service;
    Connection &m_connection;
    PolicySaver &m_saver;
    const EndApp m_endApp;
    bool m_isQuitting = false;
    networks::MaybeProblem m_problem;
};

} // namespace krtek::app
