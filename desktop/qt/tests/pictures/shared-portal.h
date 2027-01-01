// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "file-portal.h"

// Answers when a page asks for a file. There is only one for all pictures, and it stays: a page can still wait
// for its answer while the picture is taken.
inline FilePortal &filePortal() {
    static const PortalOnBus portal;
    return *portal.portal;
}
