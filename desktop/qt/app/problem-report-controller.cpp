// SPDX-License-Identifier: GPL-3.0-or-later
#include "problem-report-controller.h"

#include "account/add-time-page.h"
#include "home/app-notices.h"

#include <QClipboard>
#include <QGuiApplication>

namespace krtek::app {

ProblemReportController::ProblemReportController(Session &session, const PageEntry &entry)
    : m_session(session), m_pageId(entry.id),
      m_warnsAboutVersion(session.versions.info().suggested.has_value()) {
    connect(&session.connection, &Connection::stateChanged, this, &ProblemReportController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &ProblemReportController::update);
    update();
}

desktop::ProblemReportState ProblemReportController::input() const {
    return {.message = message(),
            .isReviewing = m_review != nullptr,
            .isCollecting = m_isCollecting,
            .appVersion = m_session.versions.current(),
            .isInternetBlocked = account::isInternetBlocked(m_session.connection.state())};
}

void ProblemReportController::update() {
    m_state = desktop::problemReportPage(input(), m_session.catalog);
    emit changed();
}

void ProblemReportController::write(const QString &message) {
    m_session.problemReport.message = message;
    update();
}

void ProblemReportController::viewLogs() {
    if (m_isCollecting)
        return;
    if (!m_logFile.isEmpty())
        return m_session.links.openFile(m_logFile);
    m_isCollecting = true;
    update();
    m_session.problemReport.logs.collect(m_session.account.savedNumber())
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

void ProblemReportController::review() {
    if (!m_state.canReview)
        return;
    m_review =
        std::make_unique<BackStep>(m_session.navigation.backSteps(), m_pageId, [this] { edit(); });
    update();
}

void ProblemReportController::edit() {
    m_review.reset();
    update();
}

void ProblemReportController::copyIssue() {
    QGuiApplication::clipboard()->setText(m_state.issueText);
}

void ProblemReportController::openIssue() {
    m_session.links.open(
        desktop::issueFor(input(), m_session.catalog).filledIn.value_or(desktop::newIssuePage));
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
