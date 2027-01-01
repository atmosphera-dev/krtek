// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/conditions.h"

#include "field-rows.h"
#include "private-networks/ip-range.h"

#include <algorithm>
#include <functional>

namespace krtek::networks {
namespace {

bool isWifiOrCable(const CurrentNetwork &network) {
    return network.transport == Transport::Wifi || network.transport == Transport::Ethernet;
}

// Empty for no range, and nothing for what is none.
std::optional<QString> rangeOf(const GroupDraft &group) {
    const auto text = QStringView(group.range).trimmed();
    return text.isEmpty() ? std::optional(QString()) : normalizeIpv4Cidr(text);
}

std::optional<ConditionGroup> groupFromDraft(const GroupDraft &draft) {
    if (wifiNameProblem(draft) || conditionRangeProblem(draft))
        return {};
    ConditionGroup group{.network = draft.network, .range = rangeOf(draft).value_or(QString())};
    if (draft.network == GroupNetwork::Wifi)
        group.wifiName = wifiNameOf(draft.wifiName).value_or(WifiName());
    return group;
}

bool sameGroupDraft(const GroupDraft &a, const GroupDraft &b) {
    const auto group = groupFromDraft(a);
    if (group != groupFromDraft(b))
        return false;
    return group || (a.network == b.network && a.wifiName.text == b.wifiName.text &&
                     a.wifiName.exactName == b.wifiName.exactName && a.range == b.range);
}

bool isUntouched(const GroupDraft &group) {
    return sameGroupDraft(group, groupDraft());
}

ConditionsDraft withChangedGroup(ConditionsDraft draft, quint64 id,
                                 const std::function<void(GroupDraft &)> &change) {
    const auto group = std::ranges::find(draft.groups, id, &GroupDraft::id);
    if (group != draft.groups.end())
        change(*group);
    return draft;
}

bool hasRange(const ConditionGroup &group, const CurrentNetwork &network) {
    if (group.range.isEmpty())
        return true;
    const RangeResult result = parseNetwork(group.range);
    const auto *range = std::get_if<Cidr>(&result);
    if (!range || !isWifiOrCable(network))
        return false;
    return std::ranges::any_of(network.addresses, [range](const QString &text) {
        const auto host = parseAddress(QStringView(text).left(text.indexOf(u'/')));
        return host && cidrContains(*range, *host);
    });
}

bool isNetworkOf(const ConditionGroup &group, const CurrentNetwork &network) {
    switch (group.network) {
    case GroupNetwork::Any:
        return true;
    case GroupNetwork::AnyWifi:
        return network.transport == Transport::Wifi;
    case GroupNetwork::Wifi:
        return network.wifiName == group.wifiName;
    case GroupNetwork::Ethernet:
        return network.transport == Transport::Ethernet;
    }
    Q_UNREACHABLE_RETURN(false);
}

// One group that matches is enough. Without one, a single one that is unknown makes all of them unknown.
NetworkMatch matchConditions(const Conditions &conditions,
                             const std::optional<CurrentNetwork> &network) {
    if (!network)
        return NetworkMatch::WaitingForNetwork;
    const auto isAny = [&](NetworkMatch match) {
        return std::ranges::any_of(conditions.groups, [&](const ConditionGroup &group) {
            return matchGroup(group, network) == match;
        });
    };
    return isAny(NetworkMatch::Match)     ? NetworkMatch::Match
           : isAny(NetworkMatch::Unknown) ? NetworkMatch::Unknown
                                          : NetworkMatch::NoMatch;
}

} // namespace

GroupDraft groupDraft(const ConditionGroup &group) {
    return {.id = createRow().id,
            .network = group.network,
            .wifiName = group.wifiName.isEmpty() ? typedWifiRow({}) : wifiRow(group.wifiName),
            .range = group.range};
}

ConditionsDraft conditionsDraft(const Conditions &conditions) {
    ConditionsDraft draft{.enabled = conditions.enabled, .mode = conditions.mode};
    for (const ConditionGroup &group : conditions.groups)
        draft.groups << groupDraft(group);
    return draft;
}

MaybeProblem wifiNameProblem(const GroupDraft &group) {
    return group.network != GroupNetwork::Wifi || wifiNameOf(group.wifiName)
               ? std::nullopt
               : MaybeProblem(EditorProblem::WifiNameInvalid);
}

MaybeProblem conditionRangeProblem(const GroupDraft &group) {
    const auto range = rangeOf(group);
    if (!range)
        return EditorProblem::ConditionRangeInvalid;
    return range->isEmpty() && group.network == GroupNetwork::Any
               ? MaybeProblem(EditorProblem::AnyWithoutRange)
               : std::nullopt;
}

bool isRepeated(const ConditionsDraft &draft, qsizetype position) {
    const auto group = groupFromDraft(draft.groups.at(position));
    return group && std::ranges::any_of(draft.groups.first(position), [&](const GroupDraft &other) {
               return groupFromDraft(other) == group;
           });
}

MaybeProblem conditionsProblem(const ConditionsDraft &draft) {
    for (qsizetype i = 0; i < draft.groups.size(); ++i) {
        const GroupDraft &group = draft.groups[i];
        if (const auto problem = wifiNameProblem(group))
            return problem;
        if (const auto problem = conditionRangeProblem(group))
            return problem;
        if (isRepeated(draft, i))
            return EditorProblem::Duplicate;
    }
    return draft.enabled && draft.groups.isEmpty() ? MaybeProblem(EditorProblem::NoCondition)
                                                   : std::nullopt;
}

std::optional<Conditions> conditionsFromDraft(const ConditionsDraft &draft) {
    if (conditionsProblem(draft))
        return {};
    Conditions conditions{.enabled = draft.enabled, .mode = draft.mode};
    for (const GroupDraft &group : draft.groups)
        conditions.groups << groupFromDraft(group).value_or(ConditionGroup());
    return conditions;
}

bool sameConditionsDraft(const ConditionsDraft &a, const ConditionsDraft &b) {
    return a.enabled == b.enabled && a.mode == b.mode &&
           std::ranges::equal(a.groups, b.groups, sameGroupDraft);
}

ConditionsDraft withGroupNetwork(ConditionsDraft draft, quint64 id, GroupNetwork network) {
    return withChangedGroup(std::move(draft), id,
                            [network](GroupDraft &group) { group.network = network; });
}

ConditionsDraft withGroupWifiName(ConditionsDraft draft, quint64 id, const QString &text) {
    return withChangedGroup(std::move(draft), id, [&text](GroupDraft &group) {
        // A name that can't be typed keeps its bytes until the text is another one.
        if (group.wifiName.text != text)
            group.wifiName = {.id = group.wifiName.id, .text = text};
    });
}

ConditionsDraft withGroupRange(ConditionsDraft draft, quint64 id, const QString &text) {
    return withChangedGroup(std::move(draft), id,
                            [&text](GroupDraft &group) { group.range = text; });
}

ConditionsDraft withoutGroup(ConditionsDraft draft, quint64 id) {
    draft.groups.removeIf([id](const GroupDraft &group) { return group.id == id; });
    return draft;
}

ConditionsDraft withNewGroup(ConditionsDraft draft) {
    if (canAddGroup(draft))
        draft.groups << groupDraft();
    return draft;
}

bool canAddGroup(const ConditionsDraft &draft) {
    return draft.groups.size() < maxConditionGroups;
}

ConditionsDraft withGroup(ConditionsDraft draft, const ConditionGroup &group) {
    if (!canAddGroup(draft, group))
        return draft;
    GroupDraft added = groupDraft(group);
    const auto empty = std::ranges::find_if(draft.groups, isUntouched);
    if (empty == draft.groups.end()) {
        draft.groups << added;
        return draft;
    }
    added.id = empty->id;
    *empty = added;
    return draft;
}

bool canAddGroup(const ConditionsDraft &draft, const std::optional<ConditionGroup> &group) {
    if (!group)
        return false;
    const bool hasRoom = canAddGroup(draft) || std::ranges::any_of(draft.groups, isUntouched);
    return hasRoom && std::ranges::none_of(draft.groups, [&group](const GroupDraft &other) {
               return groupFromDraft(other) == group;
           });
}

qsizetype addedGroup(const ConditionsDraft &before, const ConditionsDraft &after) {
    const auto changed = std::ranges::mismatch(before.groups, after.groups, sameGroupDraft);
    return changed.in2 - after.groups.begin();
}

NetworkMatch matchGroup(const ConditionGroup &group, const std::optional<CurrentNetwork> &network) {
    if (!network)
        return NetworkMatch::WaitingForNetwork;
    if (!hasRange(group, *network))
        return NetworkMatch::NoMatch;
    if (isNetworkOf(group, *network))
        return NetworkMatch::Match;
    const bool nameIsMissing = network->transport == Transport::Wifi && !network->wifiName;
    return group.network == GroupNetwork::Wifi && nameIsMissing ? NetworkMatch::Unknown
                                                                : NetworkMatch::NoMatch;
}

bool matchesNow(const GroupDraft &draft, const std::optional<CurrentNetwork> &network) {
    const auto group = groupFromDraft(draft);
    return group && matchGroup(*group, network) == NetworkMatch::Match;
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

std::optional<ConditionGroup> currentWifiGroup(const std::optional<CurrentNetwork> &network) {
    if (!network || !network->wifiName)
        return {};
    return ConditionGroup{.network = GroupNetwork::Wifi, .wifiName = *network->wifiName};
}

std::optional<ConditionGroup> currentSubnetGroup(const std::optional<CurrentNetwork> &network) {
    if (!network || !isWifiOrCable(*network))
        return {};
    for (const QString &address : network->addresses) {
        if (const auto range = normalizeIpv4Cidr(address))
            return ConditionGroup{.range = *range};
    }
    return {};
}

} // namespace krtek::networks
