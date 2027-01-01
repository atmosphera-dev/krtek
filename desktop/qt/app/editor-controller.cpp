// SPDX-License-Identifier: GPL-3.0-or-later
#include "editor-controller.h"

namespace krtek::app {

EditorController::EditorController(Session &session)
    : m_session(session), m_pageId(session.navigation.shown().id),
      m_question(session.navigation.leaveGuard()) {}

void EditorController::cancel() {
    m_session.navigation.leaveGuard().leave([this] { close(); });
}

void EditorController::close() {
    m_session.navigation.popOrMain();
}

void EditorController::closeSaved() {
    m_question.leaveSaved([this] { close(); });
}

void EditorController::setInnerStep(bool isInner) {
    if (!isInner)
        m_backStep.reset();
    else if (!m_backStep)
        m_backStep = std::make_unique<BackStep>(m_session.navigation.backSteps(), m_pageId,
                                                [this] { close(); });
}

void EditorController::closeLater() {
    QMetaObject::invokeMethod(this, &EditorController::closeSaved, Qt::QueuedConnection);
}

void EditorController::setFooter(const Footer &footer) {
    m_question.setState(footer.isDirty, footer.isSaving);
    if (footer == m_footer)
        return;
    m_footer = footer;
    keepEntries();
    emit editorChanged();
}

// Of the page as a whole: a step of it can be left and still have something in it that is not saved.
void EditorController::keepEntries() {
    if (!m_footer.isDirty || !m_footer.outlastsService)
        m_keptPage.reset();
    else if (!m_keptPage)
        m_keptPage = m_session.navigation.keepPage();
}

} // namespace krtek::app
