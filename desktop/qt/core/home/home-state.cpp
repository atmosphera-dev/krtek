// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/home-state.h"

namespace krtek::home {

Status shownMullvadStatus(const HomeState &state) {
    const bool claimsToBlock =
        state.mullvad == Status::Blocked || state.mullvad == Status::Blocking;
    return state.tableProblem && claimsToBlock ? Status::Unprotected : state.mullvad;
}

Status headline(const HomeState &state) {
    return state.tableProblem ? Status::Unprotected
                              : headline(state.mullvad, state.wireGuard, state.unprotected);
}

Names connectionNames(const HomeState &state) {
    return state.tableProblem ? Names::Nothing : connectionNames(state.mullvad, state.wireGuard);
}

mascot::State mascotFor(const HomeState &state) {
    return mascotFor(shownMullvadStatus(state), state.wireGuard);
}

} // namespace krtek::home
