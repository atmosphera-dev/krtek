// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/frame.h"

#include "capital-letters.h"
#include "home/connection-details.h"
#include "home/home-texts.h"
#include "time-left.h"

namespace krtek::home {

Hero hero(const HomeState &state, const std::optional<tunnel::Location> &place,
          const Catalog &catalog) {
    if (!state.known)
        return {};
    constexpr int longest = 14;
    const Status status = headline(state.mullvad, state.wireGuard, state.unprotected);
    const Names names = connectionNames(state.mullvad, state.wireGuard);
    const auto mole = mascotFor(state.mullvad, state.wireGuard);
    const QString text = statusText(status, catalog);
    return {.headline = text,
            .tone = toneOf(status),
            .isLong = text.size() > longest,
            .line = names == Names::Nothing ? internetLocation(place, catalog) : namesText(names),
            .established = mole.established,
            .destination = mole.destination};
}

AccountPill accountPill(const AccountInput &input, const Catalog &catalog) {
    AccountPill pill{.enabled = input.hasService};
    if (input.access == Access::LoggedOut || input.access == Access::DeviceRemoved) {
        pill.name = catalog.text(translatable("", "Log in"));
        return pill;
    }
    pill.showsLogIn = false;
    pill.deviceName = deviceNameText(input.deviceName);
    pill.outOfTime = input.access == Access::OutOfTime;
    if (pill.outOfTime)
        pill.timeLeft = catalog.text(translatable("connect-view", "Out of time"));
    else if (input.expiry)
        pill.timeLeft = timeText(input.now, *input.expiry, catalog, {.left = true});
    pill.name = catalog.text(translatable("", "Account settings"));
    pill.description = QStringLiteral("%1 %2").arg(pill.deviceName, pill.timeLeft).trimmed();
    return pill;
}

} // namespace krtek::home
