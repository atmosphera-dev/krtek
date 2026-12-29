// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/conditions.h"

#include "private-networks/ip-range.h"
#include "private-networks/wifi-name.h"

#include <algorithm>

namespace krtek::networks {
namespace {

bool isWifiOrCable(const CurrentNetwork &network) {
    return network.transport == Transport::Wifi || network.transport == Transport::Ethernet;
}

bool matchesRange(const Conditions &conditions, const CurrentNetwork &network) {
    if (!isWifiOrCable(network))
        return false;
    for (const QString &text : network.addresses) {
        const auto host = parseAddress(text.section(u'/', 0, 0));
        const bool matches =
            host && std::ranges::any_of(conditions.ranges, [&host](const QString &range) {
                const RangeResult result = parseNetwork(range);
                const auto *cidr = std::get_if<Cidr>(&result);
                return cidr && cidrContains(*cidr, *host);
            });
        if (matches)
            return true;
    }
    return false;
}

NetworkMatch matchConditions(const Conditions &conditions,
                             const std::optional<CurrentNetwork> &network) {
    if (!network)
        return NetworkMatch::WaitingForNetwork;
    const auto &name = network->wifiName;
    if ((name && conditions.wifiNames.contains(*name)) || matchesRange(conditions, *network))
        return NetworkMatch::Match;
    const bool nameIsMissing =
        network->transport == Transport::Wifi && !name && !conditions.wifiNames.isEmpty();
    return nameIsMissing ? NetworkMatch::Unknown : NetworkMatch::NoMatch;
}

} // namespace

bool hasPendingEntry(const ConditionsDraft &draft) {
    return !draft.wifiText.isEmpty() || !draft.rangeText.isEmpty();
}

MaybeProblem conditionsProblem(const ConditionsDraft &draft) {
    if (hasPendingEntry(draft))
        return EditorProblem::PendingEntry;
    const Conditions &conditions = draft.conditions;
    const bool isEmpty = conditions.wifiNames.isEmpty() && conditions.ranges.isEmpty();
    return conditions.enabled && isEmpty ? MaybeProblem(EditorProblem::NoCondition) : std::nullopt;
}

ConditionsDraft withTypedWifiName(ConditionsDraft draft, const QString &text) {
    draft.wifiText = text;
    draft.wifiProblem.reset();
    return draft;
}

ConditionsDraft withTypedRange(ConditionsDraft draft, const QString &text) {
    draft.rangeText = text;
    draft.rangeProblem.reset();
    return draft;
}

ConditionsDraft addTypedWifiName(const ConditionsDraft &draft) {
    ConditionsDraft added = addWifiName(draft, wifiNameFromText(draft.wifiText));
    if (!added.wifiProblem)
        added.wifiText.clear();
    return added;
}

ConditionsDraft addTypedRange(const ConditionsDraft &draft) {
    ConditionsDraft added = addRange(draft, draft.rangeText);
    if (!added.rangeProblem)
        added.rangeText.clear();
    return added;
}

ConditionsDraft addWifiName(ConditionsDraft draft, const std::optional<WifiName> &name) {
    draft.wifiProblem.reset();
    if (!name)
        draft.wifiProblem = EditorProblem::WifiNameInvalid;
    else if (draft.conditions.wifiNames.contains(*name))
        draft.wifiProblem = EditorProblem::Duplicate;
    else
        draft.conditions.wifiNames << *name;
    return draft;
}

ConditionsDraft addRange(ConditionsDraft draft, const QString &text) {
    const auto range = normalizeIpv4Cidr(text);
    draft.rangeProblem.reset();
    if (!range)
        draft.rangeProblem = EditorProblem::ConditionRangeInvalid;
    else if (draft.conditions.ranges.contains(*range))
        draft.rangeProblem = EditorProblem::Duplicate;
    else
        draft.conditions.ranges << *range;
    return draft;
}

ConditionsDraft removeWifiName(ConditionsDraft draft, const WifiName &name) {
    draft.conditions.wifiNames.removeAll(name);
    draft.wifiProblem.reset();
    return draft;
}

ConditionsDraft removeRange(ConditionsDraft draft, const QString &range) {
    draft.conditions.ranges.removeAll(range);
    draft.rangeProblem.reset();
    return draft;
}

ConditionsPreview previewConditions(const Conditions &conditions,
                                    const std::optional<CurrentNetwork> &network) {
    if (!conditions.enabled)
        return {};
    const NetworkMatch match = matchConditions(conditions, network);
    const bool matches = match == NetworkMatch::Match;
    const bool connects = conditions.mode == ConditionMode::PauseOnMatch ? !matches : matches;
    return {.match = match, .connects = match != NetworkMatch::WaitingForNetwork && connects};
}

std::optional<QString> currentSubnet(const std::optional<CurrentNetwork> &network) {
    if (!network || !isWifiOrCable(*network))
        return {};
    for (const QString &address : network->addresses) {
        if (const auto range = normalizeIpv4Cidr(address))
            return range;
    }
    return {};
}

} // namespace krtek::networks
