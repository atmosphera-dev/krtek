// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"
#include "settings/app-info-page.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "App info" and "What's new".
class AppInfoController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::settings::AppInfoPage state READ state NOTIFY changed)
    Q_PROPERTY(QStringList changes READ changes CONSTANT)

public:
    explicit AppInfoController(Session &session);

    const settings::AppInfoPage &state() const { return m_state; }
    const QStringList &changes() const { return m_session.versions.changelog(); }

    Q_INVOKABLE void openChanges();
    Q_INVOKABLE void openReport() { m_session.navigation.push(Route::ProblemReport); }
    Q_INVOKABLE void setJoinsBeta(bool on) { m_session.mullvadSettings.setShowBetaReleases(on); }
    Q_INVOKABLE void openUpdate();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    settings::AppInfoPage m_state;
};

} // namespace krtek::app
