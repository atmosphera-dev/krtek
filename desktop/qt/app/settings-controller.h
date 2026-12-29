// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "row-list.h"
#include "session.h"
#include "settings/settings-overview.h"

#include <qqmlregistration.h>

namespace krtek::app {

class SettingsController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::RowList *mullvad READ mullvad CONSTANT)
    Q_PROPERTY(krtek::RowList *wireGuard READ wireGuard CONSTANT)
    Q_PROPERTY(krtek::RowList *vpn READ vpn CONSTANT)
    Q_PROPERTY(krtek::RowList *tools READ tools CONSTANT)
    Q_PROPERTY(krtek::RowList *application READ application CONSTANT)
    Q_PROPERTY(krtek::RowList *support READ support CONSTANT)
    Q_PROPERTY(bool quitDisconnects READ quitDisconnects NOTIFY quitChanged)
    Q_PROPERTY(bool canQuit READ canQuit NOTIFY quitChanged)
    // Why the app stayed open.
    Q_PROPERTY(QString quitProblem READ quitProblem NOTIFY quitChanged)

public:
    explicit SettingsController(Session &session);

    RowList *mullvad() { return &m_mullvad; }
    RowList *wireGuard() { return &m_wireGuard; }
    RowList *vpn() { return &m_vpn; }
    RowList *tools() { return &m_tools; }
    RowList *application() { return &m_application; }
    RowList *support() { return &m_support; }
    bool quitDisconnects() const { return m_session.quit.disconnects(); }
    bool canQuit() const { return m_session.quit.isPossible(); }
    QString quitProblem() const;

    Q_INVOKABLE void open(const QString &key);
    Q_INVOKABLE void quit() { m_session.quit.start(); }

signals:
    void quitChanged();

private:
    using Rows = RowsOf<settings::OverviewRow>;
    void update();

    Session &m_session;
    Rows m_mullvad;
    Rows m_wireGuard;
    Rows m_vpn;
    Rows m_tools;
    Rows m_application;
    Rows m_support;
};

} // namespace krtek::app
