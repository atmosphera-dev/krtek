// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "policy-saver.h"
#include "private-networks/policy-rules.h"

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

    // False while there is nothing to change, or while a change is being saved.
    bool canChange() const;
    // The same for turning it on or off. A tunnel without its keys can't be turned on.
    bool canSwitch() const;
    void switchTo(bool on);
    void setThroughMullvad(bool on);
    // Why the last change was not saved. It goes away again by itself.
    const networks::MaybeProblem &problem() const { return m_problem; }

signals:
    void changed();

private:
    void save(const networks::TunnelChange &change);
    void setProblem(const networks::MaybeProblem &problem);

    const service::ServiceState &m_service;
    PolicySaver &m_saver;
    networks::MaybeProblem m_problem;
    QTimer m_problemTimer;
};

} // namespace krtek::app
