// SPDX-License-Identifier: GPL-3.0-or-later
#include "auto-switch-controller.h"

namespace krtek::app {

using networks::ConditionsDraft;

AutoSwitchController::AutoSwitchController(Session &session) : EditorController(session) {
    const auto tunnel = session.wireGuard.tunnel();
    if (!tunnel) {
        closeLater();
        return;
    }
    m_editor = std::make_unique<networks::ConditionsEditor>(session.policySaver, *tunnel);
    connect(m_editor.get(), &networks::Editor::changed, this, &AutoSwitchController::update);
    connect(m_editor.get(), &networks::Editor::saved, this, &AutoSwitchController::closeSaved);
    connect(&session.wireGuard, &WireGuard::changed, this, &AutoSwitchController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &AutoSwitchController::update);
    update();
}

void AutoSwitchController::update() {
    const ConditionsDraft &draft = m_editor->draft();
    const auto &networks = m_session.service.networks();
    m_state = networks::conditionsPage(
        {.draft = draft,
         .tunnel = m_session.wireGuard.tunnel().value_or(m_editor->shown()),
         .status = networks.tunnel,
         .observesNetworks = networks::observesNetworks(networks.local)},
        m_session.catalog);
    m_groups.setRows(networks::groupRows(draft, network(), m_session.catalog));
    setFooter({.isDirty = m_editor->isDirty(),
               .outlastsService = true,
               .isSaving = m_editor->isSaving(),
               .canSave = m_editor->isDirty() && !m_editor->isSaving() &&
                          !networks::conditionsProblem(draft),
               .errorText =
                   networks::conditionsErrorText(draft, m_editor->problem(), m_session.catalog)});
    emit changed();
}

std::optional<networks::CurrentNetwork> AutoSwitchController::network() const {
    const auto &status = m_session.service.networks().tunnel;
    return status ? status->network : std::nullopt;
}

void AutoSwitchController::edit(
    const std::function<ConditionsDraft(const ConditionsDraft &)> &change) {
    if (m_editor && !m_editor->isSaving())
        m_editor->setDraft(change(m_editor->draft()));
}

void AutoSwitchController::setEnabled(bool on) {
    edit([on](ConditionsDraft draft) {
        draft.enabled = on;
        return draft;
    });
}

void AutoSwitchController::chooseMode(networks::ConditionMode mode) {
    edit([mode](ConditionsDraft draft) {
        draft.mode = mode;
        return draft;
    });
}

void AutoSwitchController::add(
    const std::function<ConditionsDraft(const ConditionsDraft &)> &change) {
    if (!m_editor)
        return;
    const ConditionsDraft before = m_editor->draft();
    edit(change);
    const auto position = networks::addedGroup(before, m_editor->draft());
    if (position < m_editor->draft().groups.size())
        emit groupAdded(int(position));
}

void AutoSwitchController::addGroup() {
    add([](const ConditionsDraft &draft) { return networks::withNewGroup(draft); });
}

void AutoSwitchController::add(const std::optional<networks::ConditionGroup> &group) {
    if (group)
        add([&group](const ConditionsDraft &draft) { return networks::withGroup(draft, *group); });
}

void AutoSwitchController::addCurrentWifi() {
    add(networks::currentWifiGroup(network()));
}

void AutoSwitchController::addCurrentSubnet() {
    add(networks::currentSubnetGroup(network()));
}

void AutoSwitchController::chooseNetwork(const QString &key, networks::GroupNetwork network) {
    edit([&](const ConditionsDraft &draft) {
        return networks::withGroupNetwork(draft, key.toULongLong(), network);
    });
}

void AutoSwitchController::typeWifiName(const QString &key, const QString &text) {
    edit([&](const ConditionsDraft &draft) {
        return networks::withGroupWifiName(draft, key.toULongLong(), text);
    });
}

void AutoSwitchController::typeRange(const QString &key, const QString &text) {
    edit([&](const ConditionsDraft &draft) {
        return networks::withGroupRange(draft, key.toULongLong(), text);
    });
}

void AutoSwitchController::removeGroup(const QString &key) {
    edit([&key](const ConditionsDraft &draft) {
        return networks::withoutGroup(draft, key.toULongLong());
    });
}

void AutoSwitchController::save() {
    if (m_editor)
        m_editor->save();
}

} // namespace krtek::app
