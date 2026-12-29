// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QPointer>

#include <functional>

namespace krtek {

class LeaveQuestion;

// Asks before the user leaves an editor with changes. Every way out has to go through `leave`: Back,
// Escape and Cancel, but also what is outside of the editor, such as the gear.
class LeaveGuard {
public:
    using Leave = std::function<void()>;

    // Leaves right away, or as soon as the user has agreed to lose the changes.
    void leave(const Leave &leave);

private:
    friend class LeaveQuestion;
    // The newest editor with something to lose. It takes itself away again.
    QPointer<LeaveQuestion> m_question;
};

// Belongs to an open editor, and has to go when its page closes. It holds the user back while there
// are changes, and in the middle of saving nobody can leave at all.
class LeaveQuestion : public QObject {
    Q_OBJECT
    // Whether "Discard changes?" is on the screen.
    Q_PROPERTY(bool asking READ asking NOTIFY askingChanged FINAL)

public:
    explicit LeaveQuestion(LeaveGuard &guard, QObject *parent = nullptr);

    // `dirty`: there is something to lose. When saving starts, a question on the screen goes away.
    void setState(bool dirty, bool saving);
    bool asking() const { return m_leave != nullptr; }

    Q_INVOKABLE void keepEditing();
    Q_INVOKABLE void discard();
    // The changes were saved, so nothing is left to ask about.
    void leaveSaved(const LeaveGuard::Leave &leave);

signals:
    void askingChanged();

private:
    friend class LeaveGuard;
    void ask(const LeaveGuard::Leave &leave);
    void protect(bool isProtected);
    void setLeave(const LeaveGuard::Leave &leave);

    LeaveGuard &m_guard;
    bool m_isSaving = false;
    LeaveGuard::Leave m_leave;
};

} // namespace krtek
