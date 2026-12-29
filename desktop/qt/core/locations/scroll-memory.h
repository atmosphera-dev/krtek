// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/hop.h"

#include <array>

namespace krtek::locations {

// A place in a list: the first row that is seen, and how much of it is not. Without a row it is the start.
struct ListPosition {
    QString row{};
    qreal hidden = 0;

    bool operator==(const ListPosition &) const = default;
};

// Where the user has scrolled to, for each hop.
class ScrollMemory {
public:
    void remember(Hop hop, const ListPosition &position) { m_positions[size_t(hop)] = position; }
    // Nothing for a hop that was not shown yet.
    std::optional<ListPosition> of(Hop hop) const { return m_positions[size_t(hop)]; }
    // The rows are others now, for example after a search. So each list starts at its beginning.
    void reset(Hop shown);

private:
    std::array<std::optional<ListPosition>, 2> m_positions;
};

} // namespace krtek::locations
