// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-time.h"
#include "account/login-state.h"
#include "navigation-rules.h"

namespace krtek::account {

// Where the notice about time that is over leads, and what counts as being there.
inline const QList<Route> addTimeRoutes{Route::Expired, Route::RedeemVoucher};
inline const QList<Route> loginRoutes{Route::Login, Route::TooManyDevices};

// Whether a page shows something of the account that is logged in.
bool isAccountRoute(Route route);

// Whether nobody may go back to a page once the account is gone. The page that deletes it stays open for
// the answer, but not for anything after that.
bool isForgottenWithAccount(Route route);

// The page to show instead of one that this state has nothing for, also when the user has gone back to
// it. Nothing for the other pages.
std::optional<Route> accountRedirect(Route current, const LoginState &login, TimeState time);

// The next page when the state changes from `before`. Nothing to stay, which is always so on pages that
// are not about the account.
std::optional<Route> nextAccountRoute(Route current, const LoginState &login, TimeState time,
                                      const LoginState &before);

} // namespace krtek::account
