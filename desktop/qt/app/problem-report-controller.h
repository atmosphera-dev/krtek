// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "back-step.h"
#include "desktop/problem-report-page.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The user writes what happened, reads the whole text, and opens it in the browser. The app sends nothing.
class ProblemReportController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::desktop::ProblemReportPage state READ state NOTIFY changed)
    Q_PROPERTY(QString message READ message NOTIFY changed)
    // "You are using an old version of the app."
    Q_PROPERTY(bool warnsAboutVersion READ warnsAboutVersion NOTIFY changed)
    Q_PROPERTY(bool hasLogsProblem READ hasLogsProblem NOTIFY changed)

public:
    ProblemReportController(Session &session, const PageEntry &entry);

    const desktop::ProblemReportPage &state() const { return m_state; }
    const QString &message() const { return m_session.problemReport.message; }
    bool warnsAboutVersion() const { return m_warnsAboutVersion; }
    bool hasLogsProblem() const { return m_hasLogsProblem; }

    Q_INVOKABLE void write(const QString &message);
    Q_INVOKABLE void viewLogs();
    Q_INVOKABLE void closeLogsProblem();

    Q_INVOKABLE void review();
    Q_INVOKABLE void edit();
    Q_INVOKABLE void copyIssue();
    Q_INVOKABLE void openIssue();

    Q_INVOKABLE void openReleases();
    Q_INVOKABLE void ignoreVersion();
    Q_INVOKABLE void leave();

signals:
    void changed();

private:
    desktop::ProblemReportState input() const;
    void update();

    Session &m_session;
    const quint64 m_pageId;
    desktop::ProblemReportPage m_state;
    // Exists while the user reviews.
    std::unique_ptr<BackStep> m_review;
    bool m_isCollecting = false;
    // They are collected once for each time that the page opens.
    QString m_logFile;
    bool m_hasLogsProblem = false;
    bool m_warnsAboutVersion;
};

} // namespace krtek::app
