// SPDX-License-Identifier: GPL-3.0-or-later
// The form "Enter manually".
#pragma once

#include "catalog.h"
#include "private-networks/types.h"

#include <QVariantMap>

namespace krtek::networks {

struct ManualField {
    QString name{};
    QString ManualTunnel::*text = nullptr;
    bool isRequired = false;
    bool isSecret = false; // masked while typing
};
// In the order of the form.
const QList<ManualField> &manualFields();
QString manualFieldLabel(const QString &name, const Catalog &catalog);

// What is in the form right now, by the names of the fields. Pass it on at once and keep nothing.
ManualTunnel readManualTunnel(const QVariantMap &form);

// All that may be remembered about the form.
struct ManualProgress {
    bool isStarted = false;
    bool isComplete = false;

    bool operator==(const ManualProgress &) const = default;
};
ManualProgress manualProgress(const ManualTunnel &typed);

} // namespace krtek::networks
