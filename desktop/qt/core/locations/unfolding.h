// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/location-rows.h"

namespace krtek::locations {

// Where the rows are that are inside of the place with this key.
struct Inside {
    qsizetype first = 0;
    qsizetype count = 0;

    bool operator==(const Inside &) const = default;
};
Inside rowsInside(const QList<LocationRow> &rows, const QString &key);

// The rows while that place unfolds or folds, from 0 to 1. Those that can't be seen yet are left out, so that a
// long list only makes them one after the other. Of the last one a part is there.
QList<LocationRow> partlyUnfolded(const QList<LocationRow> &rows, const QString &key, double part);

} // namespace krtek::locations
