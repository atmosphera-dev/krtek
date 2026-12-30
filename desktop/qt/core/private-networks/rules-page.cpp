// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/rules-page.h"

#include "private-networks/editor-texts.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {

QList<RuleRow> ruleRows(const Policy &policy, const std::optional<LocalStatus> &status,
                        const Catalog &catalog) {
    const QList<RuleStatus> states = status ? status->rules : QList<RuleStatus>();
    QList<RuleRow> rows;
    const auto &rules = policy.rules;
    for (qsizetype i = 0; i < rules.size(); ++i) {
        const LocalRule &rule = rules[i];
        const auto state = std::ranges::find(states, rule.id, &RuleStatus::id);
        const bool canEdit = !canOnlyBeDeleted(rules, i);
        rows << RuleRow{.key = ruleKey(rules, i),
                        .name = ruleName(rule, catalog),
                        .ranges = rule.ranges.join(u", "_s),
                        .network = ruleNetworkText(rule, catalog),
                        .status = ruleFault(rules, i)
                                      ? damagedRuleText(!canEdit, catalog)
                                      : ruleStateText(state == states.end() ? std::nullopt
                                                                            : std::optional(*state),
                                                      catalog),
                        .canEdit = canEdit};
    }
    return rows;
}

RulesPage rulesPage(const RulesInput &input, const Catalog &catalog) {
    const bool canChange = canChangePolicy(input.condition);
    const LocalGuard guard = input.status ? input.status->localGuard : LocalGuard::NotReported;
    RulesPage page{
        .canChange = canChange,
        .hasGuard = guard != LocalGuard::NotReported,
        .guard = localGuardText(guard, catalog),
        .enableText = enableRulesText(input.status, catalog),
    };
    QString problem = policyConditionText(input.condition, catalog);
    if (problem.isEmpty())
        problem = problemText(input.problem, catalog);
    page.status = problem;
    page.statusIsProblem = !problem.isEmpty() || (input.status && input.status->unprotected);
    if (input.policy) {
        page.isOn = input.policy->enabled;
        page.excludedAppsSkip = input.policy->skipLocalRulesForExcludedApps;
        page.isEmpty = canChange && input.policy->rules.isEmpty();
        if (problem.isEmpty())
            page.status = forwardingText(*input.policy, input.status, catalog);
    }
    return page;
}

QString deleteRuleText(const LocalRule &rule, const Catalog &catalog) {
    return catalog.text(translatable("local-network-rules-feature", "Delete “%(name)s”?"),
                        {{u"name"_s, ruleName(rule, catalog)}});
}

RulePage rulePage(const RuleEditor &editor, const Catalog &catalog) {
    const RuleDraft draft = editor.draft();
    const auto &problem = editor.wifiProblem();
    return {.name = draft.name,
            .isEnabled = draft.enabled,
            .canAddWifiName = editor.canAddWifiName(),
            .wifiText = problem ? wifiRequestText(*problem, catalog) : QString()};
}

FieldNote describeRuleRange(const QString &text, const Catalog &catalog) {
    return {.problem = problemText(ruleRangeProblem(text), catalog), .hint = {}};
}

QString ruleErrorText(const RuleDraft &draft, const MaybeProblem &problem, bool canSave,
                      PolicyCondition condition, const Catalog &catalog) {
    const QString text = problemText(problem, catalog);
    if (!canSave)
        return text.isEmpty() ? policyConditionText(condition, catalog) : text;
    const auto suggested =
        problem == EditorProblem::InvalidRule ? suggestedRuleRange(draft) : std::nullopt;
    if (!suggested)
        return text;
    return text + u' ' +
           catalog.text(translatable("local-network-rules-feature", "Use %(range)s instead."),
                        {{u"range"_s, *suggested}});
}

} // namespace krtek::networks
