// SPDX-License-Identifier: GPL-3.0-or-later
// The page that leads to all settings, in the groups of Android.
#pragma once

#include "catalog.h"
#include "home/enums.h"
#include "navigation-rules.h"
#include "private-networks/policy-rules.h"
#include "settings-state.h"

#include <QUrl>

namespace krtek::settings {

// A row that can't be used is dimmed. It is never left out, because the list would jump.
struct OverviewRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString iconName MEMBER iconName)
    Q_PROPERTY(QString subtitle MEMBER subtitle)
    Q_PROPERTY(QString value MEMBER value)
    Q_PROPERTY(bool isUsable MEMBER isUsable)
    Q_PROPERTY(bool opensBrowser READ opensBrowser)

public:
    QString key{};
    QString title{};
    QString iconName{};
    QString subtitle{};
    QString value{};
    bool isUsable = true;
    std::variant<Route, QUrl> target = Route::Settings;

    bool opensBrowser() const { return std::holds_alternative<QUrl>(target); }

    bool operator==(const OverviewRow &) const = default;
};

enum class OverviewGroup { Mullvad, WireGuard, Vpn, Tools, Application, Support };

struct OverviewInput {
    // Logged in to Mullvad, with a service to talk to.
    bool hasAccount = false;
    Settings settings{};
    networks::PolicyCondition condition = networks::PolicyCondition::Loading;
    networks::SplitDnsState splitDnsState = networks::SplitDnsState::NotReported;
    QString version{};
    bool hasUpdate = false;
};

QList<OverviewRow> overviewRows(OverviewGroup group, const OverviewInput &input,
                                const Catalog &catalog);

// Quitting ends a connection, or an attempt to make one.
bool quitDisconnects(home::Status mullvad, bool isWireGuardOn);
// Until the settings are known, nobody can tell whether WireGuard has to be turned off. Without a
// service they never will be, and there is nothing to wait for.
bool canQuit(networks::PolicyCondition condition, bool hasService, bool isQuitting);

} // namespace krtek::settings
