// SPDX-License-Identifier: GPL-3.0-or-later
// "Auto-switch conditions" of test/unit/private-networks/drafts.spec.ts.
#include "network-fixtures.h"
#include "private-networks/conditions.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

class ConditionsTest : public QObject {
    Q_OBJECT

private slots:
    void addsExactNamesAndNetworksWithoutLosingWhatIsTyped() {
        const ConditionsDraft empty{.conditions = {.enabled = true}};
        QCOMPARE(conditionsProblem(empty), EditorProblem::NoCondition);
        QCOMPARE(conditionsProblem(ConditionsDraft()), MaybeProblem());
        QCOMPARE(addTypedWifiName(empty).wifiProblem, EditorProblem::WifiNameInvalid);

        const auto typed = withTypedWifiName(empty, u" Home Wi-Fi "_s);
        QCOMPARE(conditionsProblem(typed), EditorProblem::PendingEntry);
        const auto named = addTypedWifiName(typed);
        QCOMPARE(named.conditions.wifiNames, QStringList{*wifiNameFromText(u" Home Wi-Fi "_s)});
        QCOMPARE(named.wifiText, QString());
        QCOMPARE(conditionsProblem(named), MaybeProblem());
        const auto again = addTypedWifiName(withTypedWifiName(named, u" Home Wi-Fi "_s));
        QCOMPARE(again.wifiProblem, EditorProblem::Duplicate);
        QCOMPARE(withTypedWifiName(again, u"x"_s).wifiProblem, MaybeProblem());
        const auto lower = addTypedWifiName(withTypedWifiName(named, u" home wi-fi "_s));
        QCOMPARE(lower.conditions.wifiNames.size(), 2);

        QCOMPARE(addTypedRange(withTypedRange(named, u"nope"_s)).rangeProblem,
                 EditorProblem::ConditionRangeInvalid);
        const auto ranged = addTypedRange(withTypedRange(named, u"10.4.200.42/26"_s));
        QCOMPARE(ranged.conditions.ranges, QStringList{u"10.4.200.0/26"_s});
        QCOMPARE(ranged.rangeText, QString());
        const auto duplicate = addTypedRange(withTypedRange(ranged, u"10.4.200.61/26"_s));
        QCOMPARE(duplicate.rangeProblem, EditorProblem::Duplicate);
        QCOMPARE(duplicate.rangeText, u"10.4.200.61/26"_s);
    }

    void addsTheCurrentNetworkNextToWhatIsTyped() {
        const auto typed = withTypedRange(withTypedWifiName({}, u"Sh"_s), u"10."_s);
        const auto added = addRange(addWifiName(typed, burrow), u"192.168.1.0/24"_s);
        QCOMPARE(added.wifiText, u"Sh"_s);
        QCOMPARE(added.rangeText, u"10."_s);
        QCOMPARE(added.conditions.wifiNames, QStringList{burrow});
        QCOMPARE(removeWifiName(added, burrow).conditions.wifiNames, QStringList());
        QCOMPARE(removeRange(added, u"192.168.1.0/24"_s).conditions.ranges, QStringList());
    }

    void predictsWhatHappensOnTheCurrentNetwork() {
        using enum NetworkMatch;
        const Conditions pause{
            .enabled = true, .wifiNames = {burrow}, .ranges = {u"10.4.200.42/32"_s}};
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
        QCOMPARE(preview(pause, wifi), (ConditionsPreview{Match, false}));
        QCOMPARE(preview(connect, wifi), (ConditionsPreview{Match, true}));
        QCOMPARE(preview(pause, unnamed), (ConditionsPreview{Unknown, true}));
        QCOMPARE(preview(connect, unnamed), (ConditionsPreview{Unknown, false}));
        QCOMPARE(preview(pause, named(burrow)).match, Match);
        QCOMPARE(preview(pause, named(shed)).match, NoMatch);
        const auto cellular =
            with(wifi, [](auto &network) { network.transport = Transport::Cellular; });
        QCOMPARE(preview(connect, cellular), (ConditionsPreview{NoMatch, false}));
        const auto off = [](auto &conditions) { conditions.enabled = false; };
        QVERIFY(preview(with(pause, off), wifi).connects);
        QVERIFY(preview(with(connect, off), std::nullopt).connects);
        QCOMPARE(preview(pause, std::nullopt), (ConditionsPreview{WaitingForNetwork, false}));
    }

    void offersTheNetworkOfACableAsWell() {
        CurrentNetwork network{.transport = Transport::Wifi,
                               .addresses = {u"fd00::2/64"_s, u"192.168.1.40/24"_s}};
        QCOMPARE(currentSubnet(network), u"192.168.1.0/24"_s);
        network.transport = Transport::Ethernet;
        QCOMPARE(currentSubnet(network), u"192.168.1.0/24"_s);
        network.transport = Transport::Cellular;
        QVERIFY(!currentSubnet(network));
        QVERIFY(!currentSubnet({}));
    }
};

QTEST_APPLESS_MAIN(ConditionsTest)
#include "tst_conditions.moc"
