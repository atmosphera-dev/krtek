// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "split-dns-editing.h"

namespace krtek::app {

// "Edit Split DNS". With the argument `turnOn` the switch has opened it, because the stored settings
// were not complete.
class SplitDnsEditorController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::app::SplitDnsForm *form READ form CONSTANT)
    // "Save turns on Split DNS."
    Q_PROPERTY(bool turnsOn READ turnsOn NOTIFY editorChanged)

public:
    SplitDnsEditorController(Session &session, const PageEntry &entry);

    SplitDnsForm *form() { return &m_form; }
    bool turnsOn() const { return m_editing && m_editing->editor().edit().isFresh; }

    Q_INVOKABLE void openLocalRules();
    Q_INVOKABLE void save() override;

private:
    void update();

    SplitDnsForm m_form;
    std::unique_ptr<SplitDnsEditing> m_editing;
};

} // namespace krtek::app
