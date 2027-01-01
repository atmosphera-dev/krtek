// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/editors.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// A page with Cancel and Save at the bottom. It asks before changes are lost, and nobody can leave while
// it saves.
class EditorController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    // Everything on the page has to be locked: what is typed now would be lost when it closes.
    Q_PROPERTY(bool isSaving READ isSaving NOTIFY editorChanged)
    Q_PROPERTY(bool canSave READ canSave NOTIFY editorChanged)
    // Above the buttons, which stay where they are.
    Q_PROPERTY(QString errorText READ errorText NOTIFY editorChanged)
    // "Discard changes?": `asking`, `keepEditing()` and `discard()`.
    Q_PROPERTY(krtek::LeaveQuestion *question READ question CONSTANT)

public:
    explicit EditorController(Session &session);

    bool isSaving() const { return m_footer.isSaving; }
    bool canSave() const { return m_footer.canSave; }
    const QString &errorText() const { return m_footer.errorText; }
    LeaveQuestion *question() { return &m_question; }

    Q_INVOKABLE virtual void save() = 0;
    // Asks first if something would be lost.
    Q_INVOKABLE void cancel();

signals:
    void editorChanged();

protected:
    struct Footer {
        bool isDirty = false; // there is something to lose
        // Then the page also stays when the service goes away, until the user closes it.
        bool outlastsService = false;
        bool isSaving = false;
        bool canSave = false;
        QString errorText{};

        bool operator==(const Footer &) const = default;
    };
    void setFooter(const Footer &footer);
    // Where to go when it closes. It goes back, unless a page inside of another one says otherwise.
    virtual void close();
    // After everything was saved.
    void closeSaved();
    // While the page shows a step inside of itself, Back closes that and not the page.
    void setInnerStep(bool isInner);
    // For a page about something that is gone, to which the way back can lead. Not before it is there.
    void closeLater();

    Session &m_session;

private:
    void keepEntries();

    const quint64 m_pageId;
    Footer m_footer;
    LeaveQuestion m_question;
    std::unique_ptr<BackStep> m_backStep;
    std::shared_ptr<void> m_keptPage;
};

} // namespace krtek::app
