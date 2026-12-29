// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"

namespace krtek::account {

// How far the user is with logging in or creating an account, as this app sees it.
enum class LoginPhase { LoggedOut, Working, TooManyDevices, Failed, LoggedIn };

// A new account stays new until the user has seen its number and has added time to it.
enum class LoginMethod { ExistingAccount, NewAccount };

enum class LoginProblem {
    InvalidAccount,
    Communication,
    // There are too many devices, but which ones is not known.
    DeviceList,
    CreatingAccount,
    ForgettingAccount,
};

struct LoginState {
    LoginPhase phase = LoginPhase::LoggedOut;
    LoginMethod method = LoginMethod::ExistingAccount;
    LoginProblem problem = LoginProblem::InvalidAccount; // with Failed

    bool isNewAccount() const {
        return phase == LoginPhase::LoggedIn && method == LoginMethod::NewAccount;
    }
    bool operator==(const LoginState &) const = default;
};

// After the service has told about the device. An account that is logged in already keeps its state.
LoginState loginAfterDevice(const LoginState &before, Login login, bool isSameAccount);

} // namespace krtek::account
