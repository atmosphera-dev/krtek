// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/tunnel-page.h"

#include "private-networks/editor-texts.h"
#include "private-networks/import-texts.h"
#include "private-networks/ip-range.h"
#include "private-networks/routed-ranges.h"
#include "private-networks/split-dns-texts.h"
#include "private-networks/tunnel-texts.h"
#include "private-networks/wifi-name.h"

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

// Of the tunnel: the note about the settings comes first, because nothing can be changed then.
QString tunnelNote(const TunnelPageInput &input, const Catalog &catalog) {
    const QString text = policyConditionText(input.condition, catalog);
    return text.isEmpty() && input.deletion == Supported::No
               ? problemText(EditorProblem::Unsupported, catalog)
               : text;
}

} // namespace

WireGuardStep wireGuardStep(const WireGuardStepInput &input) {
    // The review takes over, and there is no way back to a page that had the keys.
    if (input.hasPreview)
        return WireGuardStep::Review;
    if (input.import)
        return *input.import;
    if (input.hasTunnel)
        return WireGuardStep::Tunnel;
    if (input.condition == PolicyCondition::Unreadable)
        return WireGuardStep::Unavailable;
    return input.condition == PolicyCondition::Loading || input.isSaved ? WireGuardStep::Nothing
                                                                        : WireGuardStep::Choices;
}

bool isImportStep(WireGuardStep step) {
    return hasKeys(step) || step == WireGuardStep::File || step == WireGuardStep::Review;
}

bool hasKeys(WireGuardStep step) {
    return step == WireGuardStep::Paste || step == WireGuardStep::Manual;
}

QString wireGuardTitle(WireGuardStep step, const Catalog &catalog) {
    if (step == WireGuardStep::Review)
        return catalog.text(translatable("wireguard-tunnel-feature", "Import WireGuard"));
    return catalog.text(translatable("home-view", "%(wireguard)s settings"),
                        {{u"wireguard"_s, protocolName(false)}});
}

bool observesNetworks(const std::optional<LocalStatus> &status) {
    return !status || status->observerAvailable;
}

TunnelPage tunnelPage(const TunnelPageInput &input, const Catalog &catalog) {
    const Tunnel &tunnel = input.tunnel;
    const bool isUnprotected = input.local && input.local->unprotected;
    const bool canChange = canChangePolicy(input.condition) && !input.isBusy;
    const QString byTunnel = blockedRangesText(tunnel.routedRanges, tunnel.allowedIps, catalog);
    const QString atHome = blockedPublicText(tunnel.routedRanges, catalog);
    const bool isDirect = !isUnprotected && input.local && input.local->rangesDirect;
    const QString &blocked = isDirect ? atHome : byTunnel;
    QStringList blockedTexts{byTunnel, atHome};
    blockedTexts.removeAll(QString());
    return {
        .isOn = tunnel.enabled,
        .status = tunnelStatusText(tunnel, input.status,
                                   {.now = input.now,
                                    .observesNetworks = observesNetworks(input.local),
                                    .isUnprotected = isUnprotected,
                                    .isDamaged = input.isDamaged},
                                   catalog),
        .isUnprotected = tunnel.enabled && isUnprotected,
        .isPaused = tunnel.enabled && !isUnprotected && input.status &&
                    input.status->phase == TunnelPhase::Paused,
        .throughMullvad = tunnel.throughMullvad,
        .conditions = conditionsText(tunnel, input.status, catalog),
        .isPausedByConditions = isPausedByConditions(tunnel, input.status),
        .protocol = protocolName(tunnel.amneziaWg),
        .routedRanges = valuesText(tunnel.routedRanges, catalog),
        .splitDns = splitDnsRowText(input.condition, input.splitDnsOn, splitDnsReport(input.local),
                                    catalog),
        .scope = tunnelScopeText(input.local, catalog),
        .scopeIsProblem = isUnprotected,
        .blockedTexts = blockedTexts,
        .blockedShown = blocked.isEmpty() ? -1 : int(blockedTexts.indexOf(blocked)),
        .canSwitch = canChange && canSwitchTunnel(tunnel, input.status),
        .canChange = canChange,
        .canDelete = canChange && input.deletion != Supported::No,
        .note = tunnelNote(input, catalog),
    };
}

ReviewPage reviewPage(const ImportState &state, const std::optional<Policy> &policy,
                      const Catalog &catalog) {
    if (!state.preview)
        return {};
    const ImportPreview &preview = *state.preview;
    const QStringList ignored = ignoredSettings(preview.ignored);
    return {
        .protocol = protocolName(preview.amneziaWg),
        .endpoint = endpointText(preview.endpointHost, preview.endpointPort),
        .addresses = valuesText(preview.addresses, catalog),
        .dns = valuesText(preview.dnsServers + preview.dnsSearch, catalog),
        .defaultRoutes = defaultRoutes(preview.allowedIps),
        .usesSplitDns = state.usesSplitDns,
        .canUseSplitDns = !state.isSaving && policy && policy->supportsSplitDnsPaths,
        .replacesSplitDns = policy && hasSplitDnsSettings(*policy),
        .ignored = ignored.join(u", "_s),
    };
}

FieldNote describeRange(const QString &text, const QStringList &allowedIps,
                        const QString &suggested, const Catalog &catalog) {
    FieldNote note{.problem = problemText(rangeProblem(text), catalog),
                   .hint = blockedRangesText({text}, allowedIps, catalog)};
    if (note.hint.isEmpty() && !text.isEmpty() && text == suggested)
        note.hint = catalog.text(
            translatable("wireguard-tunnel-feature", "Suggested from your tunnel address"));
    return note;
}

ConditionsPage conditionsPage(const ConditionsInput &input, const Catalog &catalog) {
    const ConditionsDraft &draft = input.draft;
    const auto network = input.status ? input.status->network : std::nullopt;
    const auto wifi = currentWifiGroup(network);
    const auto subnet = currentSubnetGroup(network);
    const auto addText = [&catalog](const std::optional<ConditionGroup> &group,
                                    const Message &named, const Message &unnamed,
                                    const QString &argument) {
        return group ? catalog.text(named, {{argument, groupText(*group, catalog)}})
                     : catalog.text(unnamed);
    };
    ConditionsPage page{
        .isEnabled = draft.enabled,
        .mode = draft.mode,
        .network = input.observesNetworks ? currentNetworkText(network, catalog)
                                          : problemText(EditorProblem::Unsupported, catalog),
        .live = liveConditionsText(input.tunnel, input.status,
                                   previewConditions(input.tunnel.conditions, network), catalog),
        .canAddGroup = canAddGroup(draft),
        .addWifiText = addText(
            wifi, translatable("wireguard-tunnel-feature", "Add current Wi-Fi (%(network)s)"),
            translatable("wireguard-tunnel-feature", "Add current Wi-Fi"), u"network"_s),
        .canAddWifi = canAddGroup(draft, wifi),
        .addRangeText = addText(
            subnet, translatable("wireguard-tunnel-feature", "Add current subnet (%(range)s)"),
            translatable("wireguard-tunnel-feature", "Add current subnet"), u"range"_s),
        .canAddRange = canAddGroup(draft, subnet),
    };
    // About the conditions, which do nothing while they or the tunnel are off.
    const auto conditions = conditionsFromDraft(draft);
    if (input.observesNetworks && conditions && conditions->enabled && input.tunnel.enabled &&
        *conditions != input.tunnel.conditions)
        page.future = futureConditionsText(previewConditions(*conditions, network), input.tunnel,
                                           input.status, catalog);
    return page;
}

QList<GroupRow> groupRows(const ConditionsDraft &draft,
                          const std::optional<CurrentNetwork> &network, const Catalog &catalog) {
    QList<GroupRow> rows;
    for (qsizetype i = 0; i < draft.groups.size(); ++i) {
        const GroupDraft &group = draft.groups[i];
        const bool isNamed = group.network == GroupNetwork::Wifi;
        const auto rangeProblem = conditionRangeProblem(group);
        // Of what is still missing, only the end of the page speaks.
        const auto shownProblem = [&catalog](const MaybeProblem &problem, const QString &typed) {
            return typed.isEmpty() ? QString() : problemText(problem, catalog);
        };
        const bool repeats = isRepeated(draft, i);
        rows << GroupRow{
            .key = QString::number(group.id),
            .network = group.network,
            .wifiName = group.wifiName.text,
            .hasWifiName = isNamed,
            .wifiProblem = shownProblem(wifiNameProblem(group), group.wifiName.text),
            .range = group.range,
            .rangeProblem = shownProblem(rangeProblem, group.range),
            .rangePlaceholder = group.network == GroupNetwork::Any
                                    ? u"192.168.1.0/24"_s
                                    : catalog.text(translatable("", "Any")),
            .mark = repeats ? problemText(EditorProblem::Duplicate, catalog)
                    : draft.enabled && matchesNow(group, network)
                        ? catalog.text(translatable("wireguard-tunnel-feature", "Matches now"))
                        : QString(),
            .markIsProblem = repeats,
            .hasProblem = repeats || rangeProblem || wifiNameProblem(group),
        };
    }
    return rows;
}

QString conditionsErrorText(const ConditionsDraft &draft, const MaybeProblem &problem,
                            const Catalog &catalog) {
    if (!problem)
        return problemText(conditionsProblem(draft), catalog);
    // The text about an invalid rule names fields that are not on this page.
    return problemText(problem == EditorProblem::InvalidRule ? EditorProblem::SaveFailed : *problem,
                       catalog);
}

} // namespace krtek::networks
