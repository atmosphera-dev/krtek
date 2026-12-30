// SPDX-License-Identifier: GPL-3.0-or-later
#include "growing-pause.h"

#include <algorithm>
#include <utility>

namespace krtek {

GrowingPause::GrowingPause(std::chrono::milliseconds first, std::chrono::milliseconds longest)
    : m_next(std::min(first, longest)), m_longest(longest) {}

std::chrono::milliseconds GrowingPause::next() {
    return std::exchange(m_next, std::min(2 * m_next, m_longest));
}

} // namespace krtek
