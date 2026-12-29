// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/scroll-memory.h"

namespace krtek::locations {

void ScrollMemory::reset(Hop shown) {
    remember(shown, {});
    for (auto &position : m_positions) {
        if (position)
            position = ListPosition();
    }
}

} // namespace krtek::locations
