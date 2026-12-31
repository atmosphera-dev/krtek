// SPDX-License-Identifier: GPL-3.0-or-later
// What the page "Local network sharing" and the editor of a rule show.
#pragma once

#include "catalog.h"
#include "private-networks/editors.h"

namespace krtek::networks {

struct RuleRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString ranges MEMBER ranges)
    Q_PROPERTY(QString network MEMBER network)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool canEdit MEMBER canEdit)

public:
    QString key{}; // see ruleKey()
    QString name{};
    QString ranges{};
    QString network{};
    QString status{};
    bool canEdit = true;

    bool operator==(const RuleRow &) const = default;
};
QList<RuleRow> ruleRows(const Policy &policy, const std::optional<LocalStatus> &status,
                        const Catalog &catalog);

struct RulesPage {
    Q_GADGET
    Q_PROPERTY(bool isOn MEMBER isOn)
    Q_PROPERTY(bool excludedAppsSkip MEMBER excludedAppsSkip)
    Q_PROPERTY(bool canChange MEMBER canChange)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool statusIsProblem MEMBER statusIsProblem)
    Q_PROPERTY(bool hasGuard MEMBER hasGuard)
    Q_PROPERTY(QString guard MEMBER guard)
    Q_PROPERTY(bool isEmpty MEMBER isEmpty)
    Q_PROPERTY(QString enableText MEMBER enableText)

public:
    bool isOn = false;
    bool excludedAppsSkip = true;
    bool canChange = false;
    QString status{};
    bool statusIsProblem = false;
    // Whether this service ever says something about leaving a network. Then its lines are reserved.
    bool hasGuard = false;
    QString guard{};
    // Rules can be added, and there is none.
    bool isEmpty = false;
    QString enableText{}; // of the question before the rules go on

    bool operator==(const RulesPage &) const = default;
};
struct RulesInput {
    PolicyCondition condition = PolicyCondition::Ready;
    std::optional<Policy> policy{};
    std::optional<LocalStatus> status{};
    // Of the last switch. The question about deleting shows its own problems.
    MaybeProblem problem{};
};
RulesPage rulesPage(const RulesInput &input, const Catalog &catalog);
QString deleteRuleText(const LocalRule &rule, const Catalog &catalog);

// A Wi-Fi name of a rule. It keeps its key while it is typed.
struct TextRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString text MEMBER text)

public:
    QString key{};
    QString text{};

    bool operator==(const TextRow &) const = default;
};

struct RulePage {
    Q_GADGET
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(bool isEnabled MEMBER isEnabled)
    Q_PROPERTY(bool canAddWifiName MEMBER canAddWifiName)
    Q_PROPERTY(QString wifiText MEMBER wifiText)

public:
    QString name{};
    bool isEnabled = true;
    bool canAddWifiName = true;
    QString wifiText{}; // about "Use connected Wi-Fi"

    bool operator==(const RulePage &) const = default;
};
RulePage rulePage(const RuleEditor &editor, const Catalog &catalog);
FieldNote describeRuleRange(const QString &text, const Catalog &catalog);
// The line above the buttons, with the network to use instead of an address. While the rule can't be
// saved at all, it says why.
QString ruleErrorText(const RuleDraft &draft, const MaybeProblem &problem, bool canSave,
                      PolicyCondition condition, const Catalog &catalog);

} // namespace krtek::networks
