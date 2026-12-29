// SPDX-License-Identifier: GPL-3.0-or-later
#include "split-dns-editing.h"

namespace krtek::app {

SplitDnsEditing::SplitDnsEditing(Session &session, SplitDnsForm &form,
                                 const networks::Policy &opened, const networks::SplitDnsEdit &edit)
    : m_session(session), m_form(form), m_editor(session.policySaver, opened, edit) {
    connect(&form, &SplitDnsForm::edited, &m_editor, &networks::SplitDnsEditor::setDraft);
    connect(&m_editor, &networks::Editor::changed, this, &SplitDnsEditing::update);
    connect(&session.policySaver, &PolicySaver::policyChanged, this, &SplitDnsEditing::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &SplitDnsEditing::update);
    update();
}

void SplitDnsEditing::update() {
    const networks::Policy choices = m_editor.choices();
    const auto tunnel = networks::tunnelOf(choices);
    m_form.show(m_editor.edit().draft,
                {.rules = choices.rules,
                 .tunnel = tunnel ? std::optional(networks::dnsTunnel(*tunnel)) : std::nullopt},
                choices.supportsSplitDnsPaths);
    emit changed();
}

} // namespace krtek::app
