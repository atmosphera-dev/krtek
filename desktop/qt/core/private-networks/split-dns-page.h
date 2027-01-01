// SPDX-License-Identifier: GPL-3.0-or-later
// What the page of split DNS and its fields show. The fields are also in the review of an import.
#pragma once

#include "catalog.h"
#include "field-rows.h"
#include "private-networks/policy-rules.h"
#include "private-networks/split-dns-draft.h"

#include <QVariant>

namespace krtek::networks {

struct SplitDnsPage {
    Q_GADGET
    Q_PROPERTY(bool isRepairing MEMBER isRepairing)
    Q_PROPERTY(QString warning MEMBER warning)
    Q_PROPERTY(bool isOn MEMBER isOn)
    Q_PROPERTY(bool canSwitch MEMBER canSwitch)
    Q_PROPERTY(QStringList domains MEMBER domains)
    Q_PROPERTY(QString resolver MEMBER resolver)
    Q_PROPERTY(QString resolverNote MEMBER resolverNote)
    Q_PROPERTY(QString path MEMBER path)
    Q_PROPERTY(QString rule MEMBER rule)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool statusIsProblem MEMBER statusIsProblem)

public:
    // Without a connection: split DNS was set up, but what it used is gone.
    bool isRepairing = false;
    // Why the settings can't be shown, or that they have to be edited.
    QString warning{};
    bool isOn = false;
    bool canSwitch = false;
    // The rest is empty where there is nothing to show.
    QStringList domains{};
    QString resolver{};
    // Who is asked now, which can be another server, or else when this one is.
    QString resolverNote{};
    QString path{};
    QString rule{};
    QString status{};
    bool statusIsProblem = false;

    bool operator==(const SplitDnsPage &) const = default;
};
struct SplitDnsInput {
    PolicyCondition condition = PolicyCondition::Ready;
    std::optional<Policy> policy{};
    SplitDnsReport report{};
    bool isTunnelConnected = false;
    MaybeProblem problem{};
};
SplitDnsPage splitDnsPage(const SplitDnsInput &input, const Catalog &catalog);

// While neither the first setup nor a repair is open. Editor: this is the first setup.
SplitDnsStep splitDnsStep(PolicyCondition condition, const std::optional<Policy> &policy);

struct SplitDnsFields {
    Q_GADGET
    Q_PROPERTY(QString resolver MEMBER resolver)
    Q_PROPERTY(QString resolverProblem MEMBER resolverProblem)
    Q_PROPERTY(QString resolverHint MEMBER resolverHint)
    Q_PROPERTY(QVariantList paths MEMBER paths)
    Q_PROPERTY(QVariant path MEMBER path)
    Q_PROPERTY(QString pathPlaceholder MEMBER pathPlaceholder)
    Q_PROPERTY(QString pathHelp MEMBER pathHelp)
    Q_PROPERTY(bool hasRules MEMBER hasRules)
    Q_PROPERTY(bool canChooseRule MEMBER canChooseRule)
    Q_PROPERTY(QVariantList rules MEMBER rules)
    Q_PROPERTY(QVariant rule MEMBER rule)
    Q_PROPERTY(QStringList notes MEMBER notes)
    Q_PROPERTY(bool offersLocalRules MEMBER offersLocalRules)

public:
    QString resolver{};
    QString resolverProblem{};
    QString resolverHint{};
    // For Dropdown: {value, text, help}. Without a value the stored choice can't be used any more.
    QVariantList paths{};
    QVariant path{};
    QString pathPlaceholder{};
    QString pathHelp{};
    bool hasRules = false;
    // Doesn't apply to every path, and then it is dimmed instead of removed.
    bool canChooseRule = false;
    QVariantList rules{};
    QVariant rule{};
    // Below the controls, so that none of them moves when one of these appears.
    QStringList notes{};
    bool offersLocalRules = false; // "Edit local rules"

    bool operator==(const SplitDnsFields &) const = default;
};
struct SplitDnsChoices {
    QList<LocalRule> rules{};
    std::optional<DnsTunnel> tunnel{}; // the saved one, or the one that is being imported
    bool isImport = false;
};
SplitDnsFields splitDnsFields(const SplitDnsDraft &draft, const SplitDnsChoices &choices,
                              const Catalog &catalog);
FieldNote describeDomain(const SplitDnsDraft &draft, const QString &text, const Catalog &catalog);

} // namespace krtek::networks
