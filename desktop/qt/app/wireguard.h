// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "policy-saver.h"

namespace krtek::app {

// The WireGuard tunnel, and the one place that switches it.
class WireGuard : public QObject {
    Q_OBJECT

public:
    WireGuard(const service::ServiceState &service, PolicySaver &saver,
              std::chrono::milliseconds problemStays = std::chrono::seconds(10),
              QObject *parent = nullptr);

    // Missing when no tunnel is saved.
    std::optional<networks::Tunnel> tunnel() const;
    const std::optional<networks::TunnelStatus> &status() const;
    // Traffic to WireGuard and local ranges can go out directly, although it should not.
    bool isUnprotected() const;

    bool canSwitch() const;
    void switchTo(bool on);
    // Why the last change was not saved. It goes away again by itself.
    const std::optional<networks::PolicyError> &problem() const { return m_problem; }

signals:
    void changed();

private:
    void onFinished(const networks::PolicyChange &change);
    void setProblem(const std::optional<networks::PolicyError> &problem);

    const service::ServiceState &m_service;
    PolicySaver &m_saver;
    std::optional<networks::PolicyError> m_problem;
    QTimer m_problemTimer;
};

} // namespace krtek::app
