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
    m_wifiNames.setRows(networks::wifiRows(draft.conditions.wifiNames));
    m_ranges.setRows(networks::rangeRows(draft.conditions.ranges));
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
        draft.conditions.enabled = on;
        return draft;
    });
}

void AutoSwitchController::chooseMode(networks::ConditionMode mode) {
    edit([mode](ConditionsDraft draft) {
        draft.conditions.mode = mode;
        return draft;
    });
}

void AutoSwitchController::typeWifiName(const QString &text) {
    edit(
        [&text](const ConditionsDraft &draft) { return networks::withTypedWifiName(draft, text); });
}

void AutoSwitchController::addWifiName() {
    edit([](const ConditionsDraft &draft) { return networks::addTypedWifiName(draft); });
}

void AutoSwitchController::addCurrentWifi() {
    const auto current = network();
    edit([&current](const ConditionsDraft &draft) {
        return networks::addWifiName(draft, current ? current->wifiName : std::nullopt);
    });
}

void AutoSwitchController::removeWifiName(const QString &key) {
    edit([&key](const ConditionsDraft &draft) { return networks::removeWifiName(draft, key); });
}

void AutoSwitchController::typeRange(const QString &text) {
    edit([&text](const ConditionsDraft &draft) { return networks::withTypedRange(draft, text); });
}

void AutoSwitchController::addRange() {
    edit([](const ConditionsDraft &draft) { return networks::addTypedRange(draft); });
}

void AutoSwitchController::addCurrentSubnet() {
    if (const auto subnet = networks::currentSubnet(network()))
        edit(
            [&subnet](const ConditionsDraft &draft) { return networks::addRange(draft, *subnet); });
}

void AutoSwitchController::removeRange(const QString &key) {
    edit([&key](const ConditionsDraft &draft) { return networks::removeRange(draft, key); });
}

void AutoSwitchController::save() {
    if (m_editor)
        m_editor->save();
}

} // namespace krtek::app
