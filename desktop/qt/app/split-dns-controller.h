// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "rule-form.h"
#include "split-dns-editing.h"

namespace krtek::app {

// "Split DNS". The first setup is the page itself: it opens once there is something to set up, and then
// stays until it is saved. Settings that have lost their connection are repaired in two steps, a new rule
// and then the editor, which are saved together.
class SplitDnsController : public EditorController {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    // The footer belongs to the steps Editor and Rule.
    Q_PROPERTY(krtek::networks::SplitDnsStep step READ step NOTIFY changed)
    Q_PROPERTY(krtek::networks::SplitDnsPage state READ state NOTIFY changed)
    // Of Editor
    Q_PROPERTY(krtek::app::SplitDnsForm *form READ form CONSTANT)
    Q_PROPERTY(bool turnsOn READ turnsOn NOTIFY changed)
    Q_PROPERTY(bool savesRule READ savesRule NOTIFY changed)
    // Of Rule. Its button says "Next". Null before the first one.
    Q_PROPERTY(krtek::app::RuleForm *ruleForm READ ruleForm NOTIFY changed)
    // Not one that the user comes back to from the editor.
    Q_PROPERTY(bool isNewRule READ isNewRule NOTIFY changed)

public:
    explicit SplitDnsController(Session &session);

    networks::SplitDnsStep step() const { return m_step; }
    const networks::SplitDnsPage &state() const { return m_state; }
    SplitDnsForm *form() { return &m_form; }
    bool turnsOn() const { return m_editing && m_editing->editor().edit().isFresh; }
    bool savesRule() const { return m_editing && m_editing->editor().edit().stagedRule; }
    RuleForm *ruleForm() const { return m_ruleForm.get(); }
    bool isNewRule() const { return !m_stagedRule; }

    // Opens the editor instead when the settings are not complete.
    Q_INVOKABLE void switchTo(bool on);
    Q_INVOKABLE void openEditor();
    Q_INVOKABLE void importTunnel();
    Q_INVOKABLE void addRule();
    // "Edit local rules": in a repair it is the new rule, and otherwise their page.
    Q_INVOKABLE void openLocalRules();
    Q_INVOKABLE void save() override;

signals:
    void changed();

protected:
    // A repair closes into the page.
    void close() override;

private:
    void update();
    void openSetup();
    void openRuleStep();
    void openEditorStep(const networks::Policy &opened, networks::SplitDnsEdit edit);
    void finish();

    networks::ChangeSession m_changes;
    networks::SplitDnsStep m_step = networks::SplitDnsStep::Nothing;
    networks::SplitDnsPage m_state;
    SplitDnsForm m_form;
    std::unique_ptr<SplitDnsEditing> m_editing;
    // It stays after its step until there is another one, because the page lets go of it a moment later.
    std::unique_ptr<RuleForm> m_ruleForm;
    bool m_isRuleOpen = false;
    bool m_hasStageProblem = false;
    // The settings when the repair started. Both steps compare with these to find a conflict.
    std::optional<networks::Policy> m_repair;
    std::optional<networks::LocalRule> m_stagedRule;
    std::optional<networks::SplitDnsDraft> m_stagedDraft;
    // Saving can be over a moment before the new settings are here.
    quint64 m_savedOver = 0;
};

} // namespace krtek::app
