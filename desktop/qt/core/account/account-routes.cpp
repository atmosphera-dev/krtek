// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/account-routes.h"

namespace krtek::account {
namespace {

// A new account has to show its number before anything else.
Route routeAfterLogin(const LoginState &login) {
    return login.isNewAccount() ? Route::Expired : Route::Main;
}

} // namespace

bool isAccountRoute(Route route) {
    switch (route) {
    case Route::Account:
    case Route::DeleteAccount:
    case Route::ManageDevices:
    case Route::VoucherSuccess:
    case Route::TimeAdded:
    case Route::SetupFinished:
        return true;
    default:
        return addTimeRoutes.contains(route);
    }
}

bool isForgottenWithAccount(Route route) {
    return isAccountRoute(route) || route == Route::DeleteAccountConfirmation;
}

std::optional<Route> accountRedirect(Route current, const LoginState &login, TimeState time) {
    const bool isLoggedIn = login.phase == LoginPhase::LoggedIn;
    std::optional<Route> next;
    if (loginRoutes.contains(current)) {
        if (isLoggedIn)
            next = routeAfterLogin(login);
        else
            next = login.phase == LoginPhase::TooManyDevices ? Route::TooManyDevices : Route::Login;
    } else if (!isLoggedIn && isAccountRoute(current)) {
        next = Route::Main;
    } else if (login.isNewAccount() && time != TimeState::Over && addTimeRoutes.contains(current)) {
        // It was paid while another page was open.
        next = Route::TimeAdded;
    }
    return next == current ? std::nullopt : next;
}

std::optional<Route> nextAccountRoute(Route current, const LoginState &login, TimeState time,
                                      const LoginState &before) {
    // Time can also be added before it is over. That must not take the user away from the page.
    if (addTimeRoutes.contains(current) && login.phase == LoginPhase::LoggedIn)
        return time == TimeState::Added ? std::optional(Route::TimeAdded) : std::nullopt;
    // The user went back while the account was being created, and still has to save its number.
    if (current == Route::Main && login.isNewAccount() && before.phase == LoginPhase::Working)
        return routeAfterLogin(login);
    return accountRedirect(current, login, time);
}

} // namespace krtek::account
