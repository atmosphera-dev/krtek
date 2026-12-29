// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "connection.h"
#include "policy-saver.h"

#include <QCoreApplication>

namespace krtek::app {

// "Disconnect & quit" in the settings. It turns off both connections: the service would keep WireGuard on
// by itself.
class Quit : public QObject {
    Q_OBJECT

public:
    using EndApp = std::function<void()>;

    Quit(const service::ServiceState &service, Connection &connection, PolicySaver &saver,
         EndApp endApp, QObject *parent = nullptr);

    bool disconnects() const;
    bool isPossible() const;
    // The app stays open when WireGuard can't be turned off, because the button would have promised
    // something that didn't happen.
    void start();
    // Why it stayed open.
    const networks::MaybeProblem &problem() const { return m_problem; }

signals:
    void changed();

private:
    bool hasService() const;
    bool isWireGuardOn() const;
    void turnOffWireGuard();
    void disconnectAndEnd();
    void setQuitting(bool isQuitting, const networks::MaybeProblem &problem);

    const service::ServiceState &m_service;
    Connection &m_connection;
    PolicySaver &m_saver;
    const EndApp m_endApp;
    bool m_isQuitting = false;
    networks::MaybeProblem m_problem;
};

} // namespace krtek::app
