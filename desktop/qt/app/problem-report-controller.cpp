// SPDX-License-Identifier: GPL-3.0-or-later
#include "problem-report-controller.h"

#include "account/add-time-page.h"
#include "home/app-notices.h"

namespace krtek::app {

ProblemReportController::ProblemReportController(Session &session)
    : m_session(session), m_warnsAboutVersion(session.versions.info().suggested.has_value()) {
    connect(&session.connection, &Connection::stateChanged, this, &ProblemReportController::update);
    update();
}

void ProblemReportController::update() {
    m_state = desktop::problemReportPage(
        {.isCollecting = m_isCollecting,
         .isInternetBlocked = account::isInternetBlocked(m_session.connection.state())});
    emit changed();
}

void ProblemReportController::openIssues() {
    m_session.links.open(desktop::issuesPage);
}

void ProblemReportController::viewLogs() {
    if (m_isCollecting)
        return;
    if (!m_logFile.isEmpty())
        return m_session.links.openFile(m_logFile);
    m_isCollecting = true;
    update();
    m_session.logCollector.collect(m_session.account.savedNumber())
        .then(this, [this](const std::optional<QString> &file) {
            m_isCollecting = false;
            m_logFile = file.value_or(QString());
            m_hasLogsProblem = !file;
            if (file)
                m_session.links.openFile(*file);
            update();
        });
}

void ProblemReportController::closeLogsProblem() {
    m_hasLogsProblem = false;
    update();
}

void ProblemReportController::openReleases() {
    m_session.links.open(QUrl(home::downloadPage));
}

void ProblemReportController::ignoreVersion() {
    m_warnsAboutVersion = false;
    update();
}

void ProblemReportController::leave() {
    ignoreVersion();
    m_session.navigation.popOrMain();
}

} // namespace krtek::app
