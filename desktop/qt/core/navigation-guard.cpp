// SPDX-License-Identifier: GPL-3.0-or-later
#include "navigation-guard.h"

#include <utility>

namespace krtek {

void LeaveGuard::leave(const Leave &leave) {
    if (m_question)
        m_question->ask(leave);
    else
        leave();
}

LeaveQuestion::LeaveQuestion(LeaveGuard &guard, QObject *parent)
    : QObject(parent), m_guard(guard) {}

void LeaveQuestion::setState(bool dirty, bool saving) {
    m_isSaving = saving;
    protect(dirty || saving);
    if (saving)
        setLeave(nullptr);
}

void LeaveQuestion::keepEditing() {
    setLeave(nullptr);
}

void LeaveQuestion::discard() {
    const auto leave = std::exchange(m_leave, nullptr);
    if (!leave)
        return;
    protect(false);
    emit askingChanged();
    // The last step, because it closes the page and this object with it.
    leave();
}

void LeaveQuestion::leaveSaved(const LeaveGuard::Leave &leave) {
    protect(false);
    setLeave(nullptr);
    leave();
}

void LeaveQuestion::ask(const LeaveGuard::Leave &leave) {
    if (!m_isSaving)
        setLeave(leave);
}

void LeaveQuestion::protect(bool isProtected) {
    if (isProtected)
        m_guard.m_question = this;
    else if (m_guard.m_question == this)
        m_guard.m_question = nullptr;
}

void LeaveQuestion::setLeave(const LeaveGuard::Leave &leave) {
    const bool wasAsking = asking();
    m_leave = leave;
    if (asking() != wasAsking)
        emit askingChanged();
}

} // namespace krtek
