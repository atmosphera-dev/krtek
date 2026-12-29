// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "home/enums.h"

namespace krtek::home {

// A login that is on its way or has failed is still LoggedOut.
Access mullvadAccess(account::Login login, bool outOfTime);

} // namespace krtek::home
