// SPDX-License-Identifier: GPL-3.0-or-later
// What the pages of the WireGuard tunnel show: the tunnel, the review of an import, and its conditions.
#pragma once

#include "catalog.h"
#include "field-rows.h"
#include "private-networks/conditions.h"
#include "private-networks/import-session.h"
#include "private-networks/policy-rules.h"

#include <QDateTime>

namespace krtek::networks {

struct WireGuardStepInput {
    PolicyCondition condition = PolicyCondition::Loading;
    bool hasTunnel = false;
    bool hasPreview = false;
    // The way to add a tunnel that the user has opened: Paste, File or Manual.
    std::optional<WireGuardStep> import{};
    // An import is saved, but the service has not sent the new settings yet.
    bool isSaved = false;
};
WireGuardStep wireGuardStep(const WireGuardStepInput &input);
// The steps of an import, which Back leaves one by one.
bool isImportStep(WireGuardStep step);
// The user types or pastes keys in these.
bool hasKeys(WireGuardStep step);
QString wireGuardTitle(WireGuardStep step, const Catalog &catalog);

struct TunnelPage {
    Q_GADGET
    Q_PROPERTY(bool isOn MEMBER isOn)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool isUnprotected MEMBER isUnprotected)
    Q_PROPERTY(bool isPaused MEMBER isPaused)
    Q_PROPERTY(bool throughMullvad MEMBER throughMullvad)
    Q_PROPERTY(QString conditions MEMBER conditions)
    Q_PROPERTY(bool isPausedByConditions MEMBER isPausedByConditions)
    Q_PROPERTY(QString protocol MEMBER protocol)
    Q_PROPERTY(QString routedRanges MEMBER routedRanges)
    Q_PROPERTY(QString splitDns MEMBER splitDns)
    Q_PROPERTY(QString scope MEMBER scope)
    Q_PROPERTY(bool scopeIsProblem MEMBER scopeIsProblem)
    Q_PROPERTY(QStringList blockedTexts MEMBER blockedTexts)
    Q_PROPERTY(int blockedShown MEMBER blockedShown)
    Q_PROPERTY(bool canSwitch MEMBER canSwitch)
    Q_PROPERTY(bool canChange MEMBER canChange)
    Q_PROPERTY(bool canDelete MEMBER canDelete)
    Q_PROPERTY(QString note MEMBER note)

public:
    bool isOn = false;
    QString status{};
    bool isUnprotected = false; // the status is pink
    bool isPaused = false;      // the status is green
    bool throughMullvad = false;
    QString conditions{};
    bool isPausedByConditions = false; // the value of the row is green
    QString protocol{};
    QString routedRanges{};
    QString splitDns{};
    QString scope{};
    bool scopeIsProblem = false;
    // What can be blocked of the ranges, on any network, and which of these texts is true on this one. None
    // is -1.
    QStringList blockedTexts{};
    int blockedShown = -1;
    bool canSwitch = false;
    bool canChange = false; // for everything but the switch and Delete
    bool canDelete = false;
    QString note{}; // the last thing on the page

    bool operator==(const TunnelPage &) const = default;
};

struct TunnelPageInput {
    Tunnel tunnel{};
    PolicyCondition condition = PolicyCondition::Ready;
    bool isDamaged = false; // see tunnelFault()
    bool splitDnsOn = false;
    std::optional<TunnelStatus> status{};
    std::optional<LocalStatus> local{};
    Supported deletion = Supported::Unknown;
    QDateTime now{};
    bool isBusy = false;
};
TunnelPage tunnelPage(const TunnelPageInput &input, const Catalog &catalog);

// False only when the service said that it can not tell which network the computer is on.
bool observesNetworks(const std::optional<LocalStatus> &status);

struct ReviewPage {
    Q_GADGET
    Q_PROPERTY(QString protocol MEMBER protocol)
    Q_PROPERTY(QString endpoint MEMBER endpoint)
    Q_PROPERTY(QString addresses MEMBER addresses)
    Q_PROPERTY(QString dns MEMBER dns)
    Q_PROPERTY(QStringList defaultRoutes MEMBER defaultRoutes)
    Q_PROPERTY(bool usesSplitDns MEMBER usesSplitDns)
    Q_PROPERTY(bool canUseSplitDns MEMBER canUseSplitDns)
    Q_PROPERTY(bool replacesSplitDns MEMBER replacesSplitDns)
    Q_PROPERTY(QString ignored MEMBER ignored)

public:
    QString protocol{};
    QString endpoint{};
    QString addresses{};
    QString dns{};
    QStringList defaultRoutes{}; // for information
    bool usesSplitDns = false;
    bool canUseSplitDns = false;
    bool replacesSplitDns = false; // there are settings already, which saving changes
    QString ignored{};             // empty when the service took everything

    bool operator==(const ReviewPage &) const = default;
};
// Empty without a preview.
ReviewPage reviewPage(const ImportState &state, const std::optional<Policy> &policy,
                      const Catalog &catalog);

// What is said about the field of a routed range. `suggested` is the range that Krtek made up because
// the profile has none.
FieldNote describeRange(const QString &text, const QStringList &allowedIps,
                        const QString &suggested, const Catalog &catalog);

struct ConditionsPage {
    Q_GADGET
    Q_PROPERTY(bool isEnabled MEMBER isEnabled)
    Q_PROPERTY(krtek::networks::ConditionMode mode MEMBER mode)
    Q_PROPERTY(QString network MEMBER network)
    Q_PROPERTY(QString live MEMBER live)
    Q_PROPERTY(QString future MEMBER future)
    Q_PROPERTY(bool canAddGroup MEMBER canAddGroup)
    Q_PROPERTY(QString addWifiText MEMBER addWifiText)
    Q_PROPERTY(bool canAddWifi MEMBER canAddWifi)
    Q_PROPERTY(QString addRangeText MEMBER addRangeText)
    Q_PROPERTY(bool canAddRange MEMBER canAddRange)

public:
    bool isEnabled = false;
    ConditionMode mode = ConditionMode::PauseOnMatch;
    QString network{};
    QString live{};
    QString future{};         // empty while there is nothing to save
    bool canAddGroup = false; // there is room for another one
    QString addWifiText{};
    bool canAddWifi = false; // the current one: it is known, and not a group yet
    QString addRangeText{};
    bool canAddRange = false;

    bool operator==(const ConditionsPage &) const = default;
};

struct ConditionsInput {
    ConditionsDraft draft{};
    Tunnel tunnel{}; // as it is stored now
    std::optional<TunnelStatus> status{};
    bool observesNetworks = true;
};
ConditionsPage conditionsPage(const ConditionsInput &input, const Catalog &catalog);
// The line above the buttons.
QString conditionsErrorText(const ConditionsDraft &draft, const MaybeProblem &problem,
                            const Catalog &catalog);

// A group on the page. It keeps its key while it is edited.
struct GroupRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(krtek::networks::GroupNetwork network MEMBER network)
    Q_PROPERTY(QString wifiName MEMBER wifiName)
    Q_PROPERTY(bool hasWifiName MEMBER hasWifiName)
    Q_PROPERTY(QString wifiProblem MEMBER wifiProblem)
    Q_PROPERTY(QString range MEMBER range)
    Q_PROPERTY(QString rangeProblem MEMBER rangeProblem)
    Q_PROPERTY(QString rangePlaceholder MEMBER rangePlaceholder)
    Q_PROPERTY(QString mark MEMBER mark)
    Q_PROPERTY(bool markIsProblem MEMBER markIsProblem)
    Q_PROPERTY(bool hasProblem MEMBER hasProblem)

public:
    QString key{};
    GroupNetwork network = GroupNetwork::Any;
    QString wifiName{};
    bool hasWifiName = false; // it is asked for
    QString wifiProblem{};
    QString range{};
    QString rangeProblem{};
    QString rangePlaceholder{}; // an example, or that there need not be one
    QString mark{};             // that it matches now, or that it is there twice
    bool markIsProblem = false;
    bool hasProblem =
        false; // it can't be saved, and can be removed even while the conditions are off

    bool operator==(const GroupRow &) const = default;
};
QList<GroupRow> groupRows(const ConditionsDraft &draft,
                          const std::optional<CurrentNetwork> &network, const Catalog &catalog);

} // namespace krtek::networks
