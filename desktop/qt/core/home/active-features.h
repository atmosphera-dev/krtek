// SPDX-License-Identifier: GPL-3.0-or-later
// What is switched on in the connection to Mullvad.
#pragma once

#include "catalog.h"
#include "navigation-rules.h"
#include "tunnel-state.h"

#include <QVariantMap>

namespace krtek::home {

struct FeatureRow {
    tunnel::Feature feature = tunnel::Feature::Unknown;
    bool active = true;

    bool operator==(const FeatureRow &) const = default;
};

// By priority, without those that this version doesn't know.
QList<tunnel::Feature> sortFeatures(QList<tunnel::Feature> features);

// The rows of the open page. The features can change meanwhile, for example when Mullvad disconnects
// or tries another way in. Rows then stay where they are and only become inactive, and new ones are
// added at the end.
QList<FeatureRow> updateFeatureRows(const QList<FeatureRow> &rows,
                                    const QList<tunnel::Feature> &features);

QString featureName(tunnel::Feature feature, const Catalog &catalog);
// All of them in one line, or "None".
QString featureNames(const QList<tunnel::Feature> &features, const Catalog &catalog);

// The setting behind a feature: its page, and there the row to show.
struct SettingPlace {
    Route route = Route::Settings;
    QString row{};
    // Has to be open to show the row.
    QString section{};

    bool operator==(const SettingPlace &) const = default;
};

SettingPlace settingOf(tunnel::Feature feature);

} // namespace krtek::home
