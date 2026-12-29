// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/login-state.h"

namespace krtek::account {

LoginState loginAfterDevice(const LoginState &before, Login login, bool isSameAccount) {
    if (login != Login::LoggedIn)
        return {};
    if (before.phase == LoginPhase::LoggedIn && isSameAccount)
        return before;
    const bool isCreated =
        before.phase == LoginPhase::Working && before.method == LoginMethod::NewAccount;
    return {.phase = LoginPhase::LoggedIn,
            .method = isCreated ? LoginMethod::NewAccount : LoginMethod::ExistingAccount};
}

} // namespace krtek::account
