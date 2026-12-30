// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/editors.h"

#include <algorithm>

namespace krtek::networks {
namespace {

bool canStillAnswer(WifiUnknown reason) {
    return reason == WifiUnknown::Pending || reason == WifiUnknown::PermissionMissing;
}

} // namespace

Editor::Editor(PolicyAccess &access, QObject *parent)
    : QObject(parent), m_access(access), m_changes(access) {
    connect(this, &Editor::changed, this, &Editor::keepEntries);
    connect(&m_changes, &ChangeSession::changed, this, &Editor::changed);
}

// With something to lose, the page also stays when the service goes away, until the user closes it.
void Editor::keepEntries() {
    if (!isDirty())
        m_keptPage.reset();
    else if (!m_keptPage)
        m_keptPage = m_access.keepPage();
}

void Editor::save() {
    m_changes.save(prepareChange(), [this](const PolicyChange &change) {
        if (change.next() == PolicyChange::Step::Conflict)
            rebase(change.policy());
        else if (change.next() == PolicyChange::Step::Success)
            finishSaving(change.policy());
    });
}

// The draft can have changed meanwhile, when the name of the Wi-Fi came late. Then the page stays open, and
// the next save adds that.
void Editor::finishSaving(const Policy &stored) {
    rebase(stored);
    m_isSaved = prepareChange()(stored).kind == PreparedChange::Kind::Unchanged;
    if (m_isSaved)
        emit saved();
}

void Editor::edited() {
    m_isSaved = false;
    m_changes.clearProblem();
    emit changed();
}

RangesEditor::RangesEditor(PolicyAccess &access, const Tunnel &tunnel, QObject *parent)
    : Editor(access, parent), m_shown(tunnel) {
    m_ranges.setTexts(tunnel.routedRanges);
    connect(&m_ranges, &FieldRows::edited, this, &RangesEditor::edited);
}

PrepareChange RangesEditor::prepareChange() const {
    return [shown = m_shown, ranges = m_ranges.texts()](const Policy &policy) {
        return prepareRanges(policy, shown, ranges);
    };
}

void RangesEditor::rebase(const Policy &policy) {
    m_shown = tunnelOf(policy).value_or(m_shown);
}

ConditionsEditor::ConditionsEditor(PolicyAccess &access, const Tunnel &tunnel, QObject *parent)
    : Editor(access, parent), m_draft{.conditions = tunnel.conditions}, m_shown(tunnel) {}

void ConditionsEditor::setDraft(const ConditionsDraft &draft) {
    m_draft = draft;
    edited();
}

bool ConditionsEditor::hasChanges() const {
    return hasPendingEntry(m_draft) || m_draft.conditions != m_shown.conditions;
}

PrepareChange ConditionsEditor::prepareChange() const {
    return [shown = m_shown, draft = m_draft](const Policy &policy) {
        return prepareConditions(policy, shown, draft);
    };
}

void ConditionsEditor::rebase(const Policy &policy) {
    m_shown = tunnelOf(policy).value_or(m_shown);
}

RuleEditor::RuleEditor(PolicyAccess &access, const std::optional<LocalRule> &original,
                       std::chrono::milliseconds patience, QObject *parent)
    : Editor(access, parent), m_draft(original ? ruleDraft(*original) : newRuleDraft()),
      m_baseline(m_draft), m_original(original) {
    m_ranges.setSplit([](const QString &text) { return splitRanges(text); });
    m_ranges.setTexts(m_draft.ranges);
    connect(&m_ranges, &FieldRows::edited, this, &RuleEditor::edited);
    m_patience.setSingleShot(true);
    m_patience.setInterval(patience);
    // Only explains the delay. A later answer still fills in the name.
    connect(&m_patience, &QTimer::timeout, this, [this] {
        m_wifiProblem = WifiRequestProblem::TimedOut;
        emit changed();
    });
}

RuleDraft RuleEditor::draft() const {
    RuleDraft draft = m_draft;
    draft.ranges = m_ranges.texts();
    return draft;
}

void RuleEditor::setName(const QString &name) {
    m_draft.name = name;
    edited();
}

void RuleEditor::setEnabled(bool on) {
    m_draft.enabled = on;
    edited();
}

void RuleEditor::typeWifiName(quint64 id, const QString &text) {
    QList<WifiRow> rows = m_draft.wifiNames;
    const auto row = std::ranges::find(rows, id, &WifiRow::id);
    if (row == rows.end() || row->text == text)
        return;
    *row = {.id = id, .text = text};
    setWifiNames(rows);
}

void RuleEditor::addWifiName() {
    if (canAddWifiName())
        setWifiNames(m_draft.wifiNames + QList{typedWifiRow({})});
}

void RuleEditor::removeWifiName(quint64 id) {
    QList<WifiRow> rows = m_draft.wifiNames;
    rows.removeIf([id](const WifiRow &row) { return row.id == id; });
    setWifiNames(rows);
}

// Typing a name answers the question that was still open.
void RuleEditor::setWifiNames(const QList<WifiRow> &rows) {
    m_draft.wifiNames = rows;
    stopWaiting();
    edited();
}

void RuleEditor::fillConnectedWifi(const std::optional<ConnectedWifi> &wifi) {
    if (const auto *name = wifi ? std::get_if<WifiName>(&*wifi) : nullptr) {
        fill(*name);
        return edited();
    }
    // The empty field keeps the rule from being saved for any network by accident.
    if (m_draft.wifiNames.isEmpty())
        m_draft.wifiNames << typedWifiRow({});
    const auto reason = wifi ? std::get<WifiUnknown>(*wifi) : WifiUnknown::Pending;
    stopWaiting(wifiRequestProblem(reason));
    m_isWaiting = canStillAnswer(reason);
    if (m_isWaiting)
        m_patience.start();
    edited();
}

void RuleEditor::onConnectedWifi(const std::optional<ConnectedWifi> &wifi) {
    if (!m_isWaiting || !wifi)
        return;
    if (const auto *name = std::get_if<WifiName>(&*wifi))
        fill(*name);
    else if (const auto reason = std::get<WifiUnknown>(*wifi); !canStillAnswer(reason))
        stopWaiting(wifiRequestProblem(reason));
    emit changed();
}

void RuleEditor::fill(const WifiName &name) {
    const auto rows = withWifiName(m_draft.wifiNames, name);
    m_draft.wifiNames = rows.value_or(m_draft.wifiNames);
    stopWaiting(rows ? std::nullopt : std::optional(WifiRequestProblem::TooManyNames));
}

void RuleEditor::stopWaiting(const std::optional<WifiRequestProblem> &problem) {
    m_isWaiting = false;
    m_patience.stop();
    m_wifiProblem = problem;
}

PrepareChange RuleEditor::prepareChange() const {
    return [original = m_original, draft = draft()](const Policy &policy) {
        return prepareRule(policy, original, draft);
    };
}

void RuleEditor::rebase(const Policy &policy) {
    m_original = ruleOf(policy, m_draft.id);
    if (m_original)
        m_baseline = ruleDraft(*m_original);
}

SplitDnsEditor::SplitDnsEditor(PolicyAccess &access, const Policy &opened, const SplitDnsEdit &edit,
                               QObject *parent)
    : Editor(access, parent), m_opened(opened), m_edit(edit) {}

void SplitDnsEditor::setDraft(const SplitDnsDraft &draft) {
    m_edit.draft = draft;
    edited();
}

Policy SplitDnsEditor::choices() const {
    return withStagedRule(current(), m_edit).value_or(current());
}

bool SplitDnsEditor::canSave() const {
    return isDirty() && !isSaving() &&
           prepareSplitDns(current(), m_edit).kind != PreparedChange::Kind::Refused;
}

PrepareChange SplitDnsEditor::prepareChange() const {
    return [edit = m_edit](const Policy &policy) { return prepareSplitDns(policy, edit); };
}

void SplitDnsEditor::rebase(const Policy &policy) {
    m_edit = rebased(m_edit, policy);
}

} // namespace krtek::networks
