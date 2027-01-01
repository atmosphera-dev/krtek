// SPDX-License-Identifier: GPL-3.0-or-later
// "Routed ranges" of test/unit/private-networks/drafts.spec.ts.
#include "network-fixtures.h"
#include "private-networks/routed-ranges.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

class RoutedRangesTest : public QObject {
    Q_OBJECT

private slots:
    void suggestsARangeOnlyForAProfileWithoutOne() {
        QCOMPARE(suggestedRange({u"fd00::2/128"_s, u"10.8.0.2/32"_s}), u"10.8.0.0/24"_s);
        QCOMPARE(suggestedRange({u"fd00::2/128"_s}), u"fd00::/64"_s);
        QVERIFY(!suggestedRange({}));
        QCOMPARE(initialRanges(importPreview()), QStringList{u"192.168.0.0/16"_s});
        const auto without =
            with(importPreview(), [](auto &preview) { preview.routedRanges.clear(); });
        QCOMPARE(initialRanges(without), QStringList{u"10.8.0.0/24"_s});
        QCOMPARE(defaultRoutes({u"0.0.0.0/0"_s, u"10.0.0.0/8"_s, u"::/0"_s}),
                 (QStringList{u"0.0.0.0/0"_s, u"::/0"_s}));
    }

    // The same as on the command line, mullvad-cli/src/cmds/wireguard.rs.
    void findsWhatThePeerDoesNotLetThrough() {
        const QStringList allowed{u"192.168.50.0/25"_s, u"192.168.50.128/25"_s,
                                  u"192.168.60.0/25"_s, u"fd50::/64"_s};
        // Two halves together are the whole.
        QCOMPARE(
            rangesOutside({u"192.168.50.0/24"_s, u"192.168.50.7/32"_s, u"fd50::7/128"_s}, allowed),
            QStringList());
        QCOMPARE(rangesOutside({u"192.168.60.0/24"_s}, allowed),
                 QStringList{u"192.168.60.128/25"_s});
        const QStringList elsewhere{u"10.0.0.0/8"_s, u"fd60::/64"_s};
        QCOMPARE(rangesOutside(elsewhere, allowed), elsewhere);
        QCOMPARE(rangesOutside({u"10.0.0.0/8"_s}, {u"0.0.0.0/1"_s, u"128.0.0.0/1"_s}),
                 QStringList());
        // What is not a range has its own message.
        QCOMPARE(rangesOutside({QString(), u"10.0"_s}, allowed), QStringList());
    }

    void findsTheirPublicParts() {
        QCOMPARE(publicParts({u"10.4.0.0/16"_s, u"192.168.1.0/24"_s, u"fd50::/64"_s}),
                 QStringList());
        QCOMPARE(publicParts({u"8.8.8.0/24"_s, u"10.0.0.0/7"_s}),
                 (QStringList{u"8.8.8.0/24"_s, u"11.0.0.0/8"_s}));
    }

    void findsTheFirstRangeThatCanNotBeUsed() {
        const auto policy =
            policyWith({with(localRule(), [](auto &rule) { rule.ranges = {u"fd00::/64"_s}; })});
        const auto problem = [&policy](const QStringList &ranges) {
            return rangesProblem(ranges, policy);
        };
        QCOMPARE(problem({u"10.0.0.0/8"_s, u"10.1.0.0/16"_s}), MaybeProblem());
        QCOMPARE(problem({}), MaybeProblem());
        QCOMPARE(problem({u"10.0.0.1/8"_s}), EditorProblem::RangeInvalid);
        QCOMPARE(problem({QString()}), EditorProblem::RangeInvalid);
        QCOMPARE(problem({u"0.0.0.0/0"_s}), EditorProblem::DefaultRoute);
        QCOMPARE(problem({u"fd00:0::/64"_s}), EditorProblem::RangeIsLocal);
        QCOMPARE(problem({u"fd00:0::/63"_s}), MaybeProblem());
        QCOMPARE(problem({u"fd01::/64"_s, u"fd01:0::/64"_s}), EditorProblem::RangeDuplicate);
        QCOMPARE(rangeProblem(QString()), MaybeProblem());
        QCOMPARE(rangeProblem(u"::/0"_s), EditorProblem::DefaultRoute);
    }

    void comparesRangesHoweverTheyAreSpelled() {
        QVERIFY(sameRanges({u"FD00:0::/8"_s}, {u"fd00::/8"_s}));
        QVERIFY(!sameRanges({u"10.0.0.0/8"_s, u"fd00::/8"_s}, {u"fd00::/8"_s, u"10.0.0.0/8"_s}));
        QVERIFY(!sameRanges({u"10.0"_s}, {u"10.1"_s}));
    }
};

QTEST_APPLESS_MAIN(RoutedRangesTest)
#include "tst_routed-ranges.moc"
