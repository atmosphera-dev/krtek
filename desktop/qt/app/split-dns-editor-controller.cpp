// SPDX-License-Identifier: GPL-3.0-or-later
#include "split-dns-editor-controller.h"

#include "private-networks/editor-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

SplitDnsEditorController::SplitDnsEditorController(Session &session, const PageEntry &entry)
    : EditorController(session), m_form(session.catalog) {
    const auto &policy = session.policySaver.policy();
    if (!policy) {
        closeLater();
        return;
    }
    m_editing = std::make_unique<SplitDnsEditing>(
        session, m_form, *policy,
        networks::openSplitDnsEdit(*policy, entry.arguments.contains(u"turnOn"_s)));
    connect(m_editing.get(), &SplitDnsEditing::changed, this, &SplitDnsEditorController::update);
    connect(&m_editing->editor(), &networks::Editor::saved, this,
            &SplitDnsEditorController::closeSaved);
    update();
}

void SplitDnsEditorController::update() {
    auto &editor = m_editing->editor();
    setFooter({.isDirty = editor.isDirty(),
               .outlastsService = true,
               .isSaving = editor.isSaving(),
               .canSave = editor.canSave(),
               .errorText = networks::problemText(editor.problem(), m_session.catalog)});
}

void SplitDnsEditorController::openLocalRules() {
    m_session.navigation.openFromFrame(Route::LocalNetworkSharing);
}

void SplitDnsEditorController::save() {
    if (canSave())
        m_editing->editor().save();
}

} // namespace krtek::app
