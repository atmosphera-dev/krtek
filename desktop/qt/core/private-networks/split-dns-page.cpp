// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/split-dns-page.h"

#include "private-networks/domain-name.h"
#include "private-networks/editor-texts.h"
#include "private-networks/ip-range.h"
#include "private-networks/rule-texts.h"
#include "private-networks/split-dns-texts.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

QVariantMap option(const QVariant &value, const QString &text, const QString &help = {}) {
    return {{u"value"_s, value}, {u"text"_s, text}, {u"help"_s, help}};
}

std::optional<LocalRule> ruleWith(const QList<LocalRule> &rules, const std::optional<QString> &id) {
    return ruleOf({.rules = rules}, id);
}

QString tunnelServerNote(const Catalog &catalog) {
    return catalog.text(translatable("split-dns-feature", "Only asked through WireGuard."));
}

QString resolverHint(const SplitDnsDraft &draft, const Catalog &catalog) {
    if (draft.importedResolver)
        return catalog.text(translatable("split-dns-feature", "From your WireGuard profile."));
    if (draft.path == SplitDnsPath::Tunnel && !draft.resolver.isEmpty())
        return tunnelServerNote(catalog);
    return catalog.text(
        translatable("split-dns-feature", "Enter the IP address of your router or DNS server."));
}

} // namespace

SplitDnsPage splitDnsPage(const SplitDnsInput &input, const Catalog &catalog) {
    const bool needsRepair = input.condition == PolicyCondition::SplitDnsInvalid;
    SplitDnsPage page{.warning = needsRepair ? splitDnsRepairText(catalog)
                                             : policyConditionText(input.condition, catalog),
                      .canSwitch = !needsRepair};
    if (!input.policy)
        return page;
    const SplitDns &splitDns = input.policy->splitDns;
    page.isRepairing = hasSplitDnsSettings(*input.policy);
    page.isOn = splitDns.enabled;
    page.resolver = splitDns.resolver.value_or(QString());
    for (const QString &suffix : splitDns.suffixes)
        page.domains << domainText(suffix);
    const auto path = effectivePath(splitDns);
    const auto rule =
        path && usesLocal(*path) ? ruleOf(*input.policy, splitDns.localRuleId) : std::nullopt;
    if (path)
        page.path = splitDnsPathText(*path, catalog);
    if (splitDns.enabled)
        page.resolverNote =
            splitDnsAskedText(input.report.answers, input.isTunnelConnected, catalog);
    if (page.resolverNote.isEmpty() && path == SplitDnsPath::Tunnel && !page.resolver.isEmpty())
        page.resolverNote = tunnelServerNote(catalog);
    if (rule)
        page.rule = ruleLabel(*rule, catalog);
    page.status = problemText(input.problem, catalog);
    if (page.status.isEmpty())
        page.status = splitDnsStateText(input.report, catalog);
    if (page.status.isEmpty() && rule && splitDns.enabled)
        page.status = splitDnsUsedOnText(*rule, catalog);
    page.statusIsProblem =
        input.problem.has_value() || splitDnsNeedsAttention(input.condition, input.report);
    return page;
}

SplitDnsStep splitDnsStep(PolicyCondition condition, const std::optional<Policy> &policy) {
    if (condition == PolicyCondition::Unreadable)
        return SplitDnsStep::Unavailable;
    if (condition == PolicyCondition::Loading || !policy)
        return SplitDnsStep::Nothing;
    if (!hasSplitDnsConnection(*policy))
        return SplitDnsStep::NeedsConnection;
    return hasSplitDnsSettings(*policy) ? SplitDnsStep::Summary : SplitDnsStep::Editor;
}

SplitDnsFields splitDnsFields(const SplitDnsDraft &draft, const SplitDnsChoices &choices,
                              const Catalog &catalog) {
    const auto &[rules, tunnel, isImport] = choices;
    const auto resolver = normalizeAddress(draft.resolver);
    const auto selectedId = selectedLocalRuleId(draft, rules);
    const auto selected = ruleWith(rules, selectedId);
    const auto matching = rulesForResolver(rules, resolver);
    const bool applies = usesLocal(draft.path);
    SplitDnsFields fields{
        .resolver = draft.resolver,
        .resolverProblem = problemText(resolverProblem(draft, tunnel), catalog),
        .resolverHint = resolverHint(draft, catalog),
        .pathPlaceholder = splitDnsPathText(draft.path, catalog),
        .pathHelp = splitDnsPathHelp(draft.path, selected, catalog),
        .hasRules = !rules.isEmpty(),
        .canChooseRule = applies && resolver && !matching.isEmpty(),
    };
    for (const auto path : splitDnsPaths(tunnel.has_value(), !rules.isEmpty(), isImport))
        fields.paths << option(int(path), splitDnsPathText(path, catalog),
                               splitDnsPathHelp(path, selected, catalog));
    if (!needsPathSelection(draft, tunnel))
        fields.path = int(draft.path);
    for (const LocalRule &rule : matching)
        fields.rules << option(rule.id, ruleLabel(rule, catalog));
    if (applies && ruleWith(matching, selectedId))
        fields.rule = *selectedId;

    const LocalRuleNote note = localRuleNote(draft, rules);
    if (note != LocalRuleNote::None)
        fields.notes << localRuleNoteText(note, catalog);
    if (usesTunnel(draft.path)) {
        if (!tunnel || tunnel->id != draft.tunnelId)
            fields.notes << problemText(EditorProblem::MissingTunnel, catalog);
        else if (!tunnel->enabled)
            fields.notes << catalog.text(
                translatable("split-dns-feature",
                             "WireGuard is off. Away from home, these domains have no answer."));
    }
    fields.offersLocalRules = !isImport && (note == LocalRuleNote::NotCovered ||
                                            note == LocalRuleNote::SelectedNotCovered);
    return fields;
}

FieldNote describeDomain(const SplitDnsDraft &draft, const QString &text, const Catalog &catalog) {
    return {.problem = problemText(domainProblem(draft, text), catalog),
            .hint = domainHelp(text, catalog)};
}

} // namespace krtek::networks
