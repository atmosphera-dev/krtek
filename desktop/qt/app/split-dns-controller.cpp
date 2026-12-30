// SPDX-License-Identifier: GPL-3.0-or-later
#include "split-dns-controller.h"

#include "private-networks/editor-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::app {

using networks::SplitDnsStep;

SplitDnsController::SplitDnsController(Session &session)
    : EditorController(session), m_changes(session.policySaver), m_form(session.catalog) {
    connect(&session.policySaver, &PolicySaver::policyChanged, this, &SplitDnsController::update);
    connect(&session.service, &service::ServiceState::networksChanged, this,
            &SplitDnsController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &SplitDnsController::update);
    connect(&m_changes, &networks::ChangeSession::changed, this, &SplitDnsController::update);
    update();
}

void SplitDnsController::update() {
    const auto &policy = m_session.policySaver.policy();
    const auto condition = m_session.policySaver.condition();
    const auto &local = m_session.service.networks().local;
    const Catalog &catalog = m_session.catalog;
    m_state = networks::splitDnsPage({.condition = condition,
                                      .policy = policy,
                                      .report = networks::splitDnsReport(local),
                                      .problem = m_changes.problem()},
                                     catalog);
    if (!m_editing && !m_isRuleOpen) {
        m_step = networks::splitDnsStep(condition, policy);
        if (m_step == SplitDnsStep::Editor && policy->snapshot != m_savedOver)
            return openSetup();
        if (m_step == SplitDnsStep::Editor)
            m_step = SplitDnsStep::Nothing;
    }
    Footer footer;
    if (m_editing) {
        auto &editor = m_editing->editor();
        m_step = SplitDnsStep::Editor;
        footer = {.isDirty = editor.isDirty(),
                  .isSaving = editor.isSaving(),
                  .canSave = editor.canSave(),
                  .errorText = networks::problemText(editor.problem(), catalog)};
    } else if (m_isRuleOpen) {
        auto &editor = m_ruleForm->editor();
        m_step = SplitDnsStep::Rule;
        const auto problem = m_hasStageProblem
                                 ? networks::MaybeProblem(networks::EditorProblem::InvalidRule)
                                 : std::nullopt;
        footer.canSave = condition == networks::PolicyCondition::SplitDnsInvalid;
        // Leaving also drops the rule and the fields of the other step.
        footer.isDirty = m_stagedRule || editor.isDirty();
        footer.errorText =
            networks::ruleErrorText(editor.draft(), problem, footer.canSave, condition, catalog);
    }
    footer.outlastsService = true;
    setFooter(footer);
    setInnerStep(m_repair.has_value());
    emit changed();
}

void SplitDnsController::openSetup() {
    const networks::Policy policy = *m_session.policySaver.policy();
    openEditorStep(policy, networks::openSplitDnsEdit(policy));
}

void SplitDnsController::openEditorStep(const networks::Policy &opened,
                                        networks::SplitDnsEdit edit) {
    if (m_stagedDraft && edit.stagedRule)
        edit.draft = *m_stagedDraft;
    m_editing = std::make_unique<SplitDnsEditing>(m_session, m_form, opened, edit);
    connect(m_editing.get(), &SplitDnsEditing::changed, this, &SplitDnsController::update);
    connect(&m_editing->editor(), &networks::Editor::saved, this, &SplitDnsController::finish,
            Qt::QueuedConnection);
    m_isRuleOpen = false;
    update();
}

void SplitDnsController::openRuleStep() {
    if (m_ruleForm)
        m_ruleForm.release()->deleteLater();
    m_ruleForm = std::make_unique<RuleForm>(m_session, m_stagedRule);
    m_isRuleOpen = true;
    m_hasStageProblem = false;
    connect(m_ruleForm.get(), &RuleForm::changed, this, [this] {
        if (!m_isRuleOpen)
            return;
        m_hasStageProblem = false;
        update();
    });
    m_editing.reset();
    update();
}

void SplitDnsController::switchTo(bool on) {
    const auto &policy = m_session.policySaver.policy();
    if (!policy)
        return;
    const auto prepared = networks::prepareSplitDnsSwitch(*policy, on);
    if (prepared.kind == networks::PreparedChange::Kind::Refused &&
        prepared.problem == networks::EditorProblem::SplitDnsIncomplete) {
        m_session.navigation.push(Route::SplitDnsEditor, {{u"turnOn"_s, true}});
        return;
    }
    m_changes.save([on](const networks::Policy &policy) {
        return networks::prepareSplitDnsSwitch(policy, on);
    });
}

void SplitDnsController::openEditor() {
    m_session.navigation.push(Route::SplitDnsEditor);
}

void SplitDnsController::importTunnel() {
    m_session.navigation.openFromFrame(Route::WireGuardSettings);
}

void SplitDnsController::addRule() {
    if (m_session.policySaver.condition() != networks::PolicyCondition::SplitDnsInvalid) {
        m_session.navigation.push(Route::LocalNetworkRule);
        return;
    }
    m_repair = m_session.policySaver.policy();
    openRuleStep();
}

void SplitDnsController::openLocalRules() {
    if (!m_repair) {
        m_session.navigation.openFromFrame(Route::LocalNetworkSharing);
    } else if (m_editing) {
        m_stagedDraft = m_editing->editor().edit().draft;
        openRuleStep();
    }
}

void SplitDnsController::save() {
    if (!canSave())
        return;
    if (m_editing)
        return m_editing->editor().save();
    const auto rule = networks::ruleFromDraft(m_ruleForm->editor().draft());
    m_hasStageProblem = !rule;
    if (!rule)
        return update();
    m_stagedRule = rule;
    openEditorStep(*m_repair, networks::openSplitDnsEdit(*m_repair, false, rule));
}

void SplitDnsController::finish() {
    const auto &policy = m_session.policySaver.policy();
    m_savedOver = policy ? policy->snapshot : 0;
    m_repair.reset();
    m_stagedRule.reset();
    m_stagedDraft.reset();
    m_isRuleOpen = false;
    m_editing.reset();
    update();
}

void SplitDnsController::close() {
    if (!m_repair)
        return EditorController::close();
    finish();
    m_savedOver = 0;
}

} // namespace krtek::app
