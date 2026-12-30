// SPDX-License-Identifier: GPL-3.0-or-later
// "Server IP override": other addresses for Mullvad's servers, from a file or a text.
#pragma once

#include "catalog.h"

#include <QObject>

#include <optional>

namespace krtek::settings {

struct ImportResult {
    bool worked = false;
    QString fileName{}; // empty: it was a text

    bool operator==(const ImportResult &) const = default;
};

struct OverridesPage {
    Q_GADGET
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString help MEMBER help)
    Q_PROPERTY(bool hasResult MEMBER hasResult)
    Q_PROPERTY(bool failed READ failed)
    Q_PROPERTY(QString iconName READ iconName)
    Q_PROPERTY(bool canClear MEMBER canClear)

public:
    QString title{};
    // What the last import did, for as long as it is shown.
    QString help{};
    bool hasResult = false;
    bool worked = false;
    bool canClear = false;

    bool failed() const { return hasResult && !worked; }
    QString iconName() const;
    bool operator==(const OverridesPage &) const = default;
};

OverridesPage overridesPage(bool hasOverrides, const std::optional<ImportResult> &result,
                            const Catalog &catalog);

} // namespace krtek::settings
