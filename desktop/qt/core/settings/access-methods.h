// SPDX-License-Identifier: GPL-3.0-or-later
// "API access": the ways to reach Mullvad's API.
#pragma once

#include "catalog.h"
#include "settings-state.h"

#include <QHash>
#include <QStringList>

namespace krtek::settings {

// Whether the API could be reached in a certain way.
struct AccessTest {
    bool isRunning = false;
    std::optional<bool> isReachable{};

    bool operator==(const AccessTest &) const = default;
};

struct AccessMethodRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QStringList help MEMBER help)
    Q_PROPERTY(QString helpIcon MEMBER helpIcon)
    Q_PROPERTY(bool hasDnsWarning MEMBER hasDnsWarning)
    Q_PROPERTY(bool isOn MEMBER isOn)
    Q_PROPERTY(bool isInUse MEMBER isInUse)
    Q_PROPERTY(bool isOwn MEMBER isOwn)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool isTesting MEMBER isTesting)
    Q_PROPERTY(bool hasResult MEMBER hasResult)
    Q_PROPERTY(bool isReachable MEMBER isReachable)

public:
    QString key{}; // the id
    QString name{};
    QStringList help{};
    QString helpIcon{};
    bool hasDnsWarning = false;
    bool isOn = false;
    bool isInUse = false;
    // The user has made it, so it can be changed and deleted.
    bool isOwn = false;
    // What the last test found, or that it is in use.
    QString status{};
    bool isTesting = false;
    bool hasResult = false;
    bool isReachable = false;

    bool operator==(const AccessMethodRow &) const = default;
};

QList<AccessMethodRow> accessMethodRows(const AccessMethods &methods, const QString &idInUse,
                                        const QHash<QString, AccessTest> &tests,
                                        const Catalog &catalog);

// Built in or made by the user.
std::optional<AccessMethod> findAccessMethod(const AccessMethods &methods, const QString &id);

} // namespace krtek::settings
