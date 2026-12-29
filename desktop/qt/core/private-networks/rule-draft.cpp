// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/rule-draft.h"

#include "private-networks/ip-range.h"
#include "private-networks/policy-rules.h"
#include "private-networks/wifi-name.h"

#include <QUuid>

#include <algorithm>

namespace krtek::networks {
namespace {

std::optional<WifiName> nameOf(const WifiRow &row) {
    return row.exactName ? row.exactName : wifiNameFromText(row.text);
}

QStringList filled(QStringList texts) {
    texts.removeAll(QString());
    return texts;
}

} // namespace

WifiRow typedWifiRow(const QString &text) {
    return {.id = createRow().id, .text = text};
}

WifiRow wifiRow(const WifiName &name) {
    WifiRow row = typedWifiRow(wifiNameText(name));
    if (wifiNameExactText(name) != row.text)
        row.exactName = name;
    return row;
}

RuleDraft newRuleDraft() {
    return {.id = QUuid::createUuid().toString(QUuid::WithoutBraces)};
}

RuleDraft ruleDraft(const LocalRule &rule) {
    RuleDraft draft{
        .id = rule.id, .name = rule.name, .enabled = rule.enabled, .ranges = rule.ranges};
    for (const WifiName &name : rule.wifiNames)
        draft.wifiNames << wifiRow(name);
    return draft;
}

std::optional<LocalRule> ruleFromDraft(const RuleDraft &draft) {
    LocalRule rule{.id = draft.id, .name = draft.name, .enabled = draft.enabled};
    for (const QString &text : filled(draft.ranges)) {
        const RangeResult range = parseLocalCidr(QStringView(text).trimmed());
        const auto *cidr = std::get_if<Cidr>(&range);
        if (!cidr)
            return {};
        rule.ranges << formatCidr(*cidr);
    }
    for (const WifiRow &row : draft.wifiNames) {
        // An empty field is refused, since without a name the rule would apply everywhere.
        const auto name = nameOf(row);
        if (!name)
            return {};
        rule.wifiNames << *name;
    }
    return ruleFault(rule) ? std::nullopt : std::optional(rule);
}

MaybeProblem ruleRangeProblem(const QString &text) {
    const bool isRange = std::holds_alternative<Cidr>(parseLocalCidr(QStringView(text).trimmed()));
    return text.isEmpty() || isRange ? std::nullopt : MaybeProblem(EditorProblem::RangeInvalid);
}

std::optional<QString> suggestedRuleRange(const RuleDraft &draft) {
    for (const QString &text : draft.ranges) {
        const RangeResult range = parseLocalCidr(QStringView(text).trimmed());
        if (const auto *suggested = std::get_if<SuggestedRange>(&range))
            return suggested->range;
    }
    return {};
}

bool sameRuleDraft(const RuleDraft &a, const RuleDraft &b) {
    return a.id == b.id && a.name == b.name && a.enabled == b.enabled &&
           filled(a.ranges) == filled(b.ranges) &&
           std::ranges::equal(a.wifiNames, b.wifiNames, [](const WifiRow &a, const WifiRow &b) {
               return a.text == b.text && a.exactName == b.exactName;
           });
}

std::optional<QList<WifiRow>> withWifiName(const QList<WifiRow> &rows, const WifiName &name) {
    if (std::ranges::any_of(rows, [&name](const WifiRow &row) { return nameOf(row) == name; }))
        return rows;
    QList<WifiRow> changed = rows;
    const auto empty = std::ranges::find_if(changed, &QString::isEmpty, &WifiRow::text);
    if (empty != changed.end()) {
        const quint64 id = empty->id;
        *empty = wifiRow(name);
        empty->id = id;
        return changed;
    }
    if (rows.size() >= maxWifiNamesPerRule)
        return {};
    return changed << wifiRow(name);
}

} // namespace krtek::networks
