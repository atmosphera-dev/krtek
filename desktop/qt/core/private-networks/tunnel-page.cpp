// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/tunnel-page.h"

#include "private-networks/editor-texts.h"
#include "private-networks/import-texts.h"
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
    if (input.condition == PolicyCondition::Unreadable ||
        input.condition == PolicyCondition::Invalid)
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
    const bool canChange = input.condition == PolicyCondition::Ready && !input.isBusy;
    return {
        .isOn = tunnel.enabled,
        .status = tunnelStatusText(tunnel, input.status,
                                   {.now = input.now,
                                    .observesNetworks = observesNetworks(input.local),
                                    .isUnprotected = isUnprotected},
                                   catalog),
        .isUnprotected = tunnel.enabled && isUnprotected,
        .isPaused = tunnel.enabled && !isUnprotected && input.status &&
                    input.status->phase == TunnelPhase::Paused,
        .throughMullvad = tunnel.throughMullvad,
        .conditions = conditionsText(tunnel, input.status, catalog),
        .isPausedByConditions = isPausedByConditions(tunnel, input.status),
        .protocol = protocolName(tunnel.amneziaWg),
        .routedRanges = valuesText(tunnel.routedRanges, catalog),
        .splitDns = splitDnsRowText(
            input.condition, input.splitDnsOn,
            input.local ? input.local->splitDns : SplitDnsState::NotReported, catalog),
        .scope = tunnelScopeText(isUnprotected, catalog),
        .scopeIsProblem = isUnprotected,
        .blockedRanges = blockedRangesText(tunnel.routedRanges, tunnel.allowedIps, catalog),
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
    const Conditions &conditions = input.draft.conditions;
    const auto network = input.status ? input.status->network : std::nullopt;
    const auto wifi = network ? network->wifiName : std::nullopt;
    const auto subnet = currentSubnet(network);
    ConditionsPage page{
        .isEnabled = conditions.enabled,
        .mode = conditions.mode,
        .network = input.observesNetworks ? currentNetworkText(network, catalog)
                                          : problemText(EditorProblem::Unsupported, catalog),
        .live = liveConditionsText(input.tunnel, input.status,
                                   previewConditions(input.tunnel.conditions, network), catalog),
        .typedWifi = input.draft.wifiText,
        .wifiProblem = problemText(input.draft.wifiProblem, catalog),
        .canAddWifi = wifi && !conditions.wifiNames.contains(*wifi),
        .typedRange = input.draft.rangeText,
        .rangeProblem = problemText(input.draft.rangeProblem, catalog),
        .canAddRange = subnet && !conditions.ranges.contains(*subnet),
    };
    page.addWifiText =
        wifi ? catalog.text(
                   translatable("wireguard-tunnel-feature", "Add current Wi-Fi (%(network)s)"),
                   {{u"network"_s, wifiNameText(*wifi)}})
             : catalog.text(translatable("wireguard-tunnel-feature", "Add current Wi-Fi"));
    page.addRangeText =
        subnet ? catalog.text(
                     translatable("wireguard-tunnel-feature", "Add current subnet (%(range)s)"),
                     {{u"range"_s, *subnet}})
               : catalog.text(translatable("wireguard-tunnel-feature", "Add current subnet"));
    // About the conditions, which do nothing while they or the tunnel are off.
    if (input.observesNetworks && conditions.enabled && input.tunnel.enabled &&
        conditions != input.tunnel.conditions && !conditionsProblem(input.draft))
        page.future = futureConditionsText(previewConditions(conditions, network), input.tunnel,
                                           input.status, catalog);
    return page;
}

QString conditionsErrorText(const ConditionsDraft &draft, const MaybeProblem &problem,
                            const Catalog &catalog) {
    if (!problem)
        return problemText(conditionsProblem(draft), catalog);
    const bool hasOwnText =
        problem == EditorProblem::Unsupported || problem == EditorProblem::Conflict;
    return problemText(hasOwnText ? *problem : EditorProblem::ConditionsSaveFailed, catalog);
}

QList<TextRow> wifiRows(const QList<WifiName> &names) {
    QList<TextRow> rows;
    for (const WifiName &name : names)
        rows << TextRow{.key = name, .text = wifiNameText(name)};
    return rows;
}

QList<TextRow> rangeRows(const QStringList &ranges) {
    QList<TextRow> rows;
    for (const QString &range : ranges)
        rows << TextRow{.key = range, .text = range};
    return rows;
}

} // namespace krtek::networks
