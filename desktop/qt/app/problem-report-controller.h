// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/problem-report-page.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The way to the public issues, and the logs for the user alone. The app sends nothing.
class ProblemReportController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::desktop::ProblemReportPage state READ state NOTIFY changed)
    // "You are using an old version of the app."
    Q_PROPERTY(bool warnsAboutVersion READ warnsAboutVersion NOTIFY changed)
    Q_PROPERTY(bool hasLogsProblem READ hasLogsProblem NOTIFY changed)

public:
    explicit ProblemReportController(Session &session);

    const desktop::ProblemReportPage &state() const { return m_state; }
    bool warnsAboutVersion() const { return m_warnsAboutVersion; }
    bool hasLogsProblem() const { return m_hasLogsProblem; }

    Q_INVOKABLE void openIssues();
    Q_INVOKABLE void viewLogs();
    Q_INVOKABLE void closeLogsProblem();

    Q_INVOKABLE void openReleases();
    Q_INVOKABLE void ignoreVersion();
    Q_INVOKABLE void leave();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    desktop::ProblemReportPage m_state;
    bool m_isCollecting = false;
    // They are collected once for each time that the page opens.
    QString m_logFile;
    bool m_hasLogsProblem = false;
    bool m_warnsAboutVersion;
};

} // namespace krtek::app
