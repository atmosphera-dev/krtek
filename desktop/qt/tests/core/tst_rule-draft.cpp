// SPDX-License-Identifier: GPL-3.0-or-later
// "Rule draft" of test/unit/private-networks/drafts.spec.ts.
#include "network-fixtures.h"
#include "private-networks/rule-draft.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

RuleDraft draftWith(const QStringList &ranges, const QList<WifiRow> &wifiNames = {}) {
    RuleDraft draft = newRuleDraft();
    draft.ranges = ranges;
    draft.wifiNames = wifiNames;
    return draft;
}

RuleDraft namedDraft(const QList<WifiRow> &wifiNames) {
    return draftWith({u"192.168.1.0/24"_s}, wifiNames);
}

QStringList namesOf(const RuleDraft &draft) {
    const auto rule = ruleFromDraft(draft);
    return rule ? rule->wifiNames : QStringList{u"no rule"_s};
}

} // namespace

class RuleDraftTest : public QObject {
    Q_OBJECT

private slots:
    void givesBackTheRuleThatItWasOpenedWith() {
        const auto rule = with(localRule(), [](auto &rule) {
            rule.enabled = false;
            rule.wifiNames = {burrow, binaryName};
        });
        QCOMPARE(ruleFromDraft(ruleDraft(rule)), rule);
        QVERIFY(newRuleDraft().id != newRuleDraft().id);
        QCOMPARE(newRuleDraft().id.size(), 36);
        QVERIFY(newRuleDraft().enabled);
    }

    void takesATypedNameLiterally() {
        const QString text = u"  caf\u00e9, office  "_s;
        QCOMPARE(namesOf(namedDraft({typedWifiRow(text)})), QStringList{*wifiNameFromText(text)});
        const auto opened = wifiRow(binaryName);
        QCOMPARE(opened.text, u"ff00fe"_s);
        QCOMPARE(namesOf(namedDraft({opened})), QStringList{binaryName});
        QCOMPARE(namesOf(namedDraft({typedWifiRow(opened.text)})),
                 QStringList{*wifiNameFromText(u"ff00fe"_s)});
    }

    void suggestsTheNetworkAndRefusesWhatIsNotLocal() {
        QCOMPARE(suggestedRuleRange(draftWith({u"192.168.1.42/24"_s})), u"192.168.1.0/24"_s);
        QVERIFY(!suggestedRuleRange(draftWith({u"192.168.1.0/24"_s, u"x"_s})));
        for (const QString &text : {u"192.168.1.42/24"_s, u"8.8.8.8/32"_s, u"not an address"_s}) {
            QVERIFY2(!ruleFromDraft(draftWith({text})), qPrintable(text));
            QCOMPARE(ruleRangeProblem(text), EditorProblem::RangeInvalid);
        }
        QCOMPARE(ruleRangeProblem(u" 10.0.0.0/8 "_s), MaybeProblem());
        QCOMPARE(ruleRangeProblem(QString()), MaybeProblem());
        QCOMPARE(ruleFromDraft(draftWith({u"10.0.0.0/8"_s, QString()}))->ranges,
                 QStringList{u"10.0.0.0/8"_s});
        QVERIFY(!ruleFromDraft(draftWith(QStringList(33, u"10.0.0.0/8"_s))));
        QVERIFY(!ruleFromDraft(draftWith({QString()})));
        QVERIFY(ruleFromDraft(
            with(draftWith({QString()}), [](auto &draft) { draft.enabled = false; })));
    }

    void doesNotSaveAnEmptyWifiFieldAsARuleForAnyNetwork() {
        QVERIFY(!ruleFromDraft(namedDraft({typedWifiRow({})})));
        QCOMPARE(namesOf(namedDraft({})), QStringList());
    }

    void noticesChangesButNotNewRows() {
        const auto opened = ruleDraft(localRule());
        QVERIFY(sameRuleDraft(opened, ruleDraft(localRule())));
        QVERIFY(
            sameRuleDraft(opened, with(opened, [](auto &draft) { draft.ranges << QString(); })));
        QVERIFY(!sameRuleDraft(opened, with(opened, [](auto &draft) { draft.name = u"Other"_s; })));
        QVERIFY(!sameRuleDraft(
            opened, with(opened, [](auto &draft) { draft.wifiNames << typedWifiRow({}); })));
    }

    void fillsInTheConnectedNetworkOnceAndOnlyWhereThereIsRoom() {
        const QList<WifiRow> rows{typedWifiRow(u"Shed"_s), typedWifiRow({})};
        const auto filled = withWifiName(rows, binaryName);
        QVERIFY(filled);
        QCOMPARE(filled->size(), 2);
        QCOMPARE(filled->last().id, rows.last().id);
        QCOMPARE(namesOf(namedDraft(*filled)), (QStringList{shed, binaryName}));
        QCOMPARE(withWifiName(*filled, binaryName)->size(), 2);
        QCOMPARE(withWifiName(*filled, burrow)->size(), 3);
        QList<WifiRow> full;
        for (int i = 0; i < 16; ++i)
            full << typedWifiRow(QString::number(i));
        QVERIFY(!withWifiName(full, burrow));
    }
};

QTEST_APPLESS_MAIN(RuleDraftTest)
#include "tst_rule-draft.moc"
