// SPDX-License-Identifier: GPL-3.0-or-later
#include "editor-controller.h"

namespace krtek::app {

EditorController::EditorController(Session &session)
    : m_session(session), m_question(session.navigation.leaveGuard()) {}

void EditorController::cancel() {
    m_session.navigation.leaveGuard().leave([this] { close(); });
}

void EditorController::close() {
    m_session.navigation.popOrMain();
}

void EditorController::closeSaved() {
    m_question.leaveSaved([this] { close(); });
}

void EditorController::closeLater() {
    QMetaObject::invokeMethod(this, &EditorController::closeSaved, Qt::QueuedConnection);
}

void EditorController::setFooter(const Footer &footer) {
    m_question.setState(footer.isDirty, footer.isSaving);
    if (footer == m_footer)
        return;
    m_footer = footer;
    emit editorChanged();
}

} // namespace krtek::app
