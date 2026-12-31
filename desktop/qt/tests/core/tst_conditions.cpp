// SPDX-License-Identifier: GPL-3.0-or-later
#include "network-fixtures.h"
#include "private-networks/conditions.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

const QString home = u"10.4.0.0/16"_s;
const ConditionGroup namedHome{.network = GroupNetwork::Wifi, .wifiName = burrow, .range = home};
const ConditionGroup cableHome{.network = GroupNetwork::Ethernet, .range = home};

ConditionsDraft draftOf(const QList<ConditionGroup> &groups) {
    return conditionsDraft({.enabled = true, .groups = groups});
}

QList<ConditionGroup> groupsOf(const ConditionsDraft &draft) {
    if (const auto conditions = conditionsFromDraft(draft))
        return conditions->groups;
    return {ConditionGroup{.range = u"not valid"_s}};
}

quint64 idOf(const ConditionsDraft &draft, qsizetype position) {
    return draft.groups.at(position).id;
}

} // namespace

class ConditionsTest : public QObject {
    Q_OBJECT

private slots:
    void givesBackWhatIsStored() {
        const Conditions stored{
            .enabled = true,
            .mode = ConditionMode::ConnectOnlyOnMatch,
            .groups = {namedHome,
                       cableHome,
                       {.network = GroupNetwork::AnyWifi},
                       {.range = home},
                       {.network = GroupNetwork::Wifi, .wifiName = binaryName}}};
        QCOMPARE(conditionsFromDraft(conditionsDraft(stored)), stored);
        QVERIFY(sameConditionsDraft(conditionsDraft(stored), conditionsDraft(stored)));
    }

    void namesTheFirstThingThatIsWrong() {
        QCOMPARE(conditionsProblem(draftOf({})), EditorProblem::NoCondition);
        QCOMPARE(conditionsProblem(ConditionsDraft()), MaybeProblem());
        auto draft = withNewGroup(draftOf({cableHome}));
        const auto added = idOf(draft, 1);
        QCOMPARE(conditionsProblem(draft), EditorProblem::AnyWithoutRange);
        draft = withGroupRange(draft, added, u"nope"_s);
        QCOMPARE(conditionsProblem(draft), EditorProblem::ConditionRangeInvalid);
        QVERIFY(!conditionsFromDraft(draft));
        // Also with what a computer has as its own address.
        draft = withGroupRange(draft, added, u" 10.4.200.42/16 "_s);
        QCOMPARE(conditionsProblem(draft), MaybeProblem());
        QCOMPARE(groupsOf(draft).last(), ConditionGroup{.range = home});
        draft = withGroupNetwork(draft, added, GroupNetwork::Wifi);
        QCOMPARE(conditionsProblem(draft), EditorProblem::WifiNameInvalid);
        QCOMPARE(conditionsProblem(withGroupWifiName(draft, added, QString(33, u'x'))),
                 EditorProblem::WifiNameInvalid);
        draft = withGroupNetwork(draft, added, GroupNetwork::Ethernet);
        QCOMPARE(conditionsProblem(draft), EditorProblem::Duplicate);
        QVERIFY(!isRepeated(draft, 0));
        QVERIFY(isRepeated(draft, 1));
        // Without the conditions there can be no group, but none that is wrong.
        draft.enabled = false;
        QVERIFY(!conditionsFromDraft(draft));
        QCOMPARE(groupsOf(withoutGroup(withoutGroup(draft, added), idOf(draft, 0))),
                 QList<ConditionGroup>());
    }

    void keepsWhatIsTypedForAnotherNetwork() {
        auto draft = withNewGroup(draftOf({}));
        const auto id = idOf(draft, 0);
        draft = withGroupNetwork(draft, id, GroupNetwork::Wifi);
        draft = withGroupWifiName(draft, id, u" Home Wi-Fi "_s);
        const auto other = withGroupNetwork(draft, id, GroupNetwork::Ethernet);
        QCOMPARE(groupsOf(other), QList{ConditionGroup{.network = GroupNetwork::Ethernet}});
        const auto again = groupsOf(withGroupNetwork(other, id, GroupNetwork::Wifi));
        QCOMPARE(again.first().wifiName, *wifiNameFromText(u" Home Wi-Fi "_s));
        // Nothing happens to a group that is gone.
        QVERIFY(sameConditionsDraft(withGroupRange(draft, id + 1, home), draft));
    }

    void keepsTheBytesOfANameThatCanNotBeTyped() {
        auto draft = draftOf({{.network = GroupNetwork::Wifi, .wifiName = binaryName}});
        const auto id = idOf(draft, 0);
        const QString shown = draft.groups.first().wifiName.text;
        QCOMPARE(groupsOf(withGroupWifiName(draft, id, shown)).first().wifiName, binaryName);
        QCOMPARE(groupsOf(withGroupWifiName(draft, id, u"Shed"_s)).first().wifiName, shed);
    }

    void tellsAChangeFromTheSameInOtherWords() {
        const auto draft = draftOf({cableHome});
        const auto id = idOf(draft, 0);
        QVERIFY(sameConditionsDraft(withGroupRange(draft, id, u"10.4.1.2/16"_s), draft));
        QVERIFY(!sameConditionsDraft(withGroupRange(draft, id, u"10.4.1.2/1"_s), draft));
        QVERIFY(!sameConditionsDraft(withNewGroup(draft), draft));
        auto off = draft;
        off.enabled = false;
        QVERIFY(!sameConditionsDraft(off, draft));
        // Settings that are damaged are no change of the user.
        const QList<ConditionGroup> damaged{cableHome, cableHome, {}};
        QVERIFY(sameConditionsDraft(draftOf(damaged), draftOf(damaged)));
    }

    void addsTheCurrentNetworkInAnEmptyGroupOrANewOne() {
        const ConditionGroup subnet{.range = u"192.168.1.0/24"_s};
        const auto one = draftOf({cableHome});
        QCOMPARE(groupsOf(withGroup(one, subnet)), (QList{cableHome, subnet}));
        QCOMPARE(addedGroup(one, withGroup(one, subnet)), 1);
        const auto two = withNewGroup(one);
        const auto filled = withGroup(two, subnet);
        QCOMPARE(groupsOf(filled), (QList{cableHome, subnet}));
        QCOMPARE(idOf(filled, 1), idOf(two, 1));
        QCOMPARE(addedGroup(two, filled), 1);
        QVERIFY(!canAddGroup(filled, subnet));
        QVERIFY(!canAddGroup(filled, std::nullopt));
        QVERIFY(sameConditionsDraft(withGroup(filled, subnet), filled));
        QCOMPARE(addedGroup(filled, filled), 2);
    }

    void hasRoomForSoMany() {
        ConditionsDraft draft = draftOf({});
        for (int i = 0; i < maxConditionGroups; ++i) {
            QVERIFY(canAddGroup(draft));
            draft = withGroup(draft, {.range = u"10.4.%1.0/24"_s.arg(i)});
        }
        QVERIFY(conditionsFromDraft(draft));
        QVERIFY(!canAddGroup(draft));
        QVERIFY(!canAddGroup(draft, cableHome));
        QCOMPARE(withNewGroup(draft).groups.size(), maxConditionGroups);
    }

    void matchesOnlyWhenAllPartsDo() {
        using enum NetworkMatch;
        const CurrentNetwork cable{.transport = Transport::Ethernet,
                                   .addresses = {u"fd00::2/64"_s, u"10.4.10.104/24"_s}};
        const auto elsewhere =
            with(cable, [](auto &network) { network.addresses = {u"192.168.1.40/24"_s}; });
        const auto wifi = [&cable](const std::optional<WifiName> &name) {
            return with(cable, [&name](auto &network) {
                network.transport = Transport::Wifi;
                network.wifiName = name;
            });
        };
        const ConditionGroup anyWifi{.network = GroupNetwork::AnyWifi, .range = home};
        const ConditionGroup ethernet{.network = GroupNetwork::Ethernet};
        QCOMPARE(matchGroup(cableHome, cable), Match);
        QCOMPARE(matchGroup(cableHome, elsewhere), NoMatch);
        QCOMPARE(matchGroup(cableHome, wifi(burrow)), NoMatch);
        QCOMPARE(matchGroup(ethernet, elsewhere), Match);
        QCOMPARE(matchGroup({.range = home}, wifi({})), Match);
        QCOMPARE(matchGroup(anyWifi, wifi({})), Match);
        QCOMPARE(matchGroup(anyWifi, cable), NoMatch);
        QCOMPARE(matchGroup(namedHome, wifi(burrow)), Match);
        QCOMPARE(matchGroup(namedHome, wifi(shed)), NoMatch);
        QCOMPARE(matchGroup(namedHome, cable), NoMatch);
        // The name only makes a difference where the range is right.
        QCOMPARE(matchGroup(namedHome, wifi({})), Unknown);
        const auto unnamedElsewhere =
            with(elsewhere, [](auto &network) { network.transport = Transport::Wifi; });
        QCOMPARE(matchGroup(namedHome, unnamedElsewhere), NoMatch);
        QCOMPARE(matchGroup(cableHome, {}), WaitingForNetwork);
        const auto cellular =
            with(cable, [](auto &network) { network.transport = Transport::Cellular; });
        QCOMPARE(matchGroup({.range = home}, cellular), NoMatch);

        QVERIFY(matchesNow(groupDraft(cableHome), cable));
        QVERIFY(!matchesNow(groupDraft(cableHome), elsewhere));
        QVERIFY(!matchesNow(groupDraft(), cable));
    }

    void predictsWhatHappensOnTheCurrentNetwork() {
        using enum NetworkMatch;
        const Conditions pause{.enabled = true,
                               .groups = {{.network = GroupNetwork::Wifi, .wifiName = burrow},
                                          {.range = u"10.4.200.42/32"_s}}};
        const auto connect = with(
            pause, [](auto &conditions) { conditions.mode = ConditionMode::ConnectOnlyOnMatch; });
        const CurrentNetwork wifi{.transport = Transport::Wifi, .addresses = {u"10.4.200.42/26"_s}};
        const CurrentNetwork unnamed{.transport = Transport::Wifi};
        const auto preview = [](const Conditions &conditions, const auto &network) {
            return previewConditions(conditions, network);
        };
        const auto named = [&](const WifiName &name) {
            return with(unnamed, [&](auto &network) { network.wifiName = name; });
        };
        // One group that matches is enough, whatever is not known about another one.
        QCOMPARE(preview(pause, wifi), (ConditionsPreview{Match, false}));
        QCOMPARE(preview(connect, wifi), (ConditionsPreview{Match, true}));
        QCOMPARE(preview(pause, unnamed), (ConditionsPreview{Unknown, true}));
        QCOMPARE(preview(connect, unnamed), (ConditionsPreview{Unknown, false}));
        QCOMPARE(preview(pause, named(burrow)).match, Match);
        QCOMPARE(preview(pause, named(shed)).match, NoMatch);
        const auto off = [](auto &conditions) { conditions.enabled = false; };
        QVERIFY(preview(with(pause, off), wifi).connects);
        QVERIFY(preview(with(connect, off), std::nullopt).connects);
        QCOMPARE(preview(pause, std::nullopt), (ConditionsPreview{WaitingForNetwork, false}));
    }

    void offersTheNetworkOfACableAsWell() {
        CurrentNetwork network{.transport = Transport::Wifi,
                               .addresses = {u"fd00::2/64"_s, u"192.168.1.40/24"_s}};
        const ConditionGroup subnet{.range = u"192.168.1.0/24"_s};
        QCOMPARE(currentSubnetGroup(network), subnet);
        QVERIFY(!currentWifiGroup(network));
        network.wifiName = burrow;
        QCOMPARE(currentWifiGroup(network),
                 (ConditionGroup{.network = GroupNetwork::Wifi, .wifiName = burrow}));
        network.transport = Transport::Ethernet;
        QCOMPARE(currentSubnetGroup(network), subnet);
        network.transport = Transport::Cellular;
        QVERIFY(!currentSubnetGroup(network));
        QVERIFY(!currentSubnetGroup({}));
        QVERIFY(!currentWifiGroup({}));
    }
};

QTEST_APPLESS_MAIN(ConditionsTest)
#include "tst_conditions.moc"
