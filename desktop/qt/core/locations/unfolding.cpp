// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/unfolding.h"

#include <algorithm>
#include <cmath>

namespace krtek::locations {

Inside rowsInside(const QList<LocationRow> &rows, const QString &key) {
    const auto place = std::ranges::find(rows, key, &LocationRow::key);
    if (place == rows.end())
        return {};
    const auto end = std::find_if(place + 1, rows.end(), [place](const LocationRow &row) {
        return row.kind != RowKind::Place || row.level <= place->level;
    });
    return {.first = place + 1 - rows.begin(), .count = end - place - 1};
}

QList<LocationRow> partlyUnfolded(const QList<LocationRow> &rows, const QString &key, double part) {
    const auto [first, count] = rowsInside(rows, key);
    const double seen = std::clamp(part, 0.0, 1.0) * double(count);
    const auto shown = qsizetype(std::ceil(seen));
    auto result = rows;
    result.remove(first + shown, count - shown);
    for (qsizetype i = first; i < first + shown; ++i)
        result[i].isMoving = true;
    if (shown > 0)
        result[first + shown - 1].shownPart = seen - double(shown - 1);
    return result;
}

} // namespace krtek::locations
