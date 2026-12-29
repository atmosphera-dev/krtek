// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "catalog.h"

#include <QSet>

namespace krtek::account {

// An account can't have more.
inline constexpr int mostDevices = 5;

struct DeviceRow {
    QString id{};
    QString name{};
    QString created{};
    // It can't be removed here.
    bool isCurrent = false;
    // It is about to go.
    bool isRemoving = false;
    QString removeName{}; // for screen readers

    bool operator==(const DeviceRow &) const = default;
};

// The device in use comes first.
QList<DeviceRow> deviceRows(const QList<Device> &devices, const QString &currentName,
                            const QSet<QString> &removing, const Catalog &catalog);

// The question before a device is removed, with its name in bold.
QString removeQuestion(const QString &deviceName, const Catalog &catalog);

} // namespace krtek::account
