// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account.h"
#include "navigation.h"

namespace krtek::app {

// Leads on when the login or the time of the account changes, and away from pages that have nothing to
// show any more. It never leaves a page that is not about the account.
class AccountNavigation : public QObject {
    Q_OBJECT

public:
    AccountNavigation(const Account &account, Navigation &navigation,
                      std::chrono::milliseconds loginResultTime, QObject *parent = nullptr);

private:
    void onAccountChanged();
    void onAccountReplaced();
    void onPageChanged();
    void go(std::optional<Route> next);
    void finishLogin();

    const Account &m_account;
    Navigation &m_navigation;
    account::LoginState m_before;
    // The result of a login can be read for a moment.
    QTimer m_loginResult{this};
};

} // namespace krtek::app
