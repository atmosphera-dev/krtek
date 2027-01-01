// SPDX-License-Identifier: GPL-3.0-or-later
// The conditions that turn the WireGuard tunnel on and off by themselves, while they are edited.
#pragma once

#include "private-networks/rule-draft.h"
#include "private-networks/types.h"

namespace krtek::networks {

// A group as it is typed. What the chosen network doesn't use stays until the page closes, so that
// choosing the other one again brings it back.
struct GroupDraft {
    quint64 id = 0;
    GroupNetwork network = GroupNetwork::Any;
    WifiRow wifiName{};
    QString range{};
};
GroupDraft groupDraft(const ConditionGroup &group = {});

struct ConditionsDraft {
    bool enabled = false;
    ConditionMode mode = ConditionMode::PauseOnMatch;
    QList<GroupDraft> groups{};
};
ConditionsDraft conditionsDraft(const Conditions &conditions);

MaybeProblem wifiNameProblem(const GroupDraft &group);
// Also when there is none, but there has to be one.
MaybeProblem conditionRangeProblem(const GroupDraft &group);
// Whether a group before it is the same.
bool isRepeated(const ConditionsDraft &draft, qsizetype position);
// The first one from the top.
MaybeProblem conditionsProblem(const ConditionsDraft &draft);
// The conditions to save, or nothing if something has to be corrected first.
std::optional<Conditions> conditionsFromDraft(const ConditionsDraft &draft);
// Whether saving one would store the same as saving the other. Groups that can't be saved are compared
// by what is typed.
bool sameConditionsDraft(const ConditionsDraft &a, const ConditionsDraft &b);

// They change nothing if there is no such group, or no room.
ConditionsDraft withGroupNetwork(ConditionsDraft draft, quint64 id, GroupNetwork network);
ConditionsDraft withGroupWifiName(ConditionsDraft draft, quint64 id, const QString &text);
ConditionsDraft withGroupRange(ConditionsDraft draft, quint64 id, const QString &text);
ConditionsDraft withoutGroup(ConditionsDraft draft, quint64 id);
// An empty one, for the user to fill in.
ConditionsDraft withNewGroup(ConditionsDraft draft);
bool canAddGroup(const ConditionsDraft &draft);
// A known one. It takes the place of the first that is still empty.
ConditionsDraft withGroup(ConditionsDraft draft, const ConditionGroup &group);
bool canAddGroup(const ConditionsDraft &draft, const std::optional<ConditionGroup> &group);
// Where the group is that was added.
qsizetype addedGroup(const ConditionsDraft &before, const ConditionsDraft &after);

enum class NetworkMatch { Match, NoMatch, Unknown, WaitingForNetwork };

NetworkMatch matchGroup(const ConditionGroup &group, const std::optional<CurrentNetwork> &network);
// Of a group that is being edited: whether it is complete, and matches now.
bool matchesNow(const GroupDraft &group, const std::optional<CurrentNetwork> &network);

struct ConditionsPreview {
    NetworkMatch match = NetworkMatch::NoMatch;
    // Whether WireGuard would run on this network.
    bool connects = true;

    bool operator==(const ConditionsPreview &) const = default;
};
// What the conditions mean on the current network. The service makes the real decision.
ConditionsPreview previewConditions(const Conditions &conditions,
                                    const std::optional<CurrentNetwork> &network);

// The groups to offer for the current network. Unlike on Android, a cable has a subnet too.
std::optional<ConditionGroup> currentWifiGroup(const std::optional<CurrentNetwork> &network);
std::optional<ConditionGroup> currentSubnetGroup(const std::optional<CurrentNetwork> &network);

} // namespace krtek::networks
