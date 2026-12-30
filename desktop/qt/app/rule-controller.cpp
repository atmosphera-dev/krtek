// SPDX-License-Identifier: GPL-3.0-or-later
#include "rule-controller.h"

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

// The rule as it is when the editor opens. It stays when the rule changes or goes away.
std::optional<networks::LocalRule> storedRule(const Session &session, const PageEntry &entry) {
    const auto &policy = session.policySaver.policy();
    return policy ? networks::ruleOf(*policy, entry.arguments.value(u"id"_s).toString())
                  : std::nullopt;
}

} // namespace

RuleController::RuleController(Session &session, const PageEntry &entry)
    : EditorController(session), m_isNew(!entry.arguments.contains(u"id"_s)),
      m_form(session, storedRule(session, entry)) {
    connect(&m_form, &RuleForm::changed, this, &RuleController::update);
    connect(&m_form.editor(), &networks::Editor::saved, this, &RuleController::closeSaved);
    connect(&session.policySaver, &PolicySaver::policyChanged, this, &RuleController::update);
    update();
    if (!m_isNew && !storedRule(session, entry))
        closeLater();
}

void RuleController::update() {
    auto &editor = m_form.editor();
    const auto condition = m_session.policySaver.condition();
    const bool canSave = networks::canChangePolicy(condition);
    setFooter({.isDirty = editor.isDirty(),
               .outlastsService = true,
               .isSaving = editor.isSaving(),
               .canSave = canSave && !editor.isSaving(),
               .errorText = networks::ruleErrorText(editor.draft(), editor.problem(), canSave,
                                                    condition, m_session.catalog)});
}

void RuleController::save() {
    if (canSave())
        m_form.editor().save();
}

} // namespace krtek::app
