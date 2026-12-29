// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <chrono>

namespace krtek {

// How long to wait before each next attempt: twice as long as the time before, up to a limit.
class GrowingPause {
public:
    GrowingPause(std::chrono::milliseconds first, std::chrono::milliseconds longest);

    std::chrono::milliseconds next();

private:
    std::chrono::milliseconds m_next;
    std::chrono::milliseconds m_longest;
};

} // namespace krtek
