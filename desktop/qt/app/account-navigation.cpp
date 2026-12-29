// SPDX-License-Identifier: GPL-3.0-or-later
#include "account-navigation.h"

#include "account/account-routes.h"

#include <utility>

namespace krtek::app {

AccountNavigation::AccountNavigation(const Account &account, Navigation &navigation,
                                     std::chrono::milliseconds loginResultTime, QObject *parent)
    : QObject(parent), m_account(account), m_navigation(navigation) {
    m_loginResult.setSingleShot(true);
    m_loginResult.setInterval(loginResultTime);
    connect(&m_loginResult, &QTimer::timeout, this, &AccountNavigation::finishLogin);
    connect(&account, &Account::replaced, this, &AccountNavigation::onAccountReplaced);
    connect(&account, &Account::changed, this, &AccountNavigation::onAccountChanged);
    connect(&navigation, &Navigation::shownChanged, this, &AccountNavigation::onPageChanged);
}

void AccountNavigation::onAccountChanged() {
    const auto &login = m_account.login();
    const auto before = std::exchange(m_before, login);
    // The next account must not get to see anything of this one.
    if (login.phase != account::LoginPhase::LoggedIn)
        m_navigation.forget([](Route route) { return account::isForgottenWithAccount(route); });
    go(account::nextAccountRoute(m_navigation.current().route, login, m_account.timeState(),
                                 before));
}

// Whatever the page was waiting for, asked or had to say was about the account before.
void AccountNavigation::onAccountReplaced() {
    if (account::isForgottenWithAccount(m_navigation.current().route))
        m_navigation.renew();
}

// The user may have gone back to a page from before.
void AccountNavigation::onPageChanged() {
    go(account::accountRedirect(m_navigation.current().route, m_account.login(),
                                m_account.timeState()));
}

void AccountNavigation::go(std::optional<Route> next) {
    if (!next)
        return;
    const Route current = m_navigation.current().route;
    if (current == Route::Login && m_account.isLoggedIn()) {
        if (!m_loginResult.isActive())
            m_loginResult.start();
        return;
    }
    m_loginResult.stop();
    m_navigation.reset(*next, stateTransition(current, *next));
}

// The user may have opened something else in the meantime, or the account may be gone again.
void AccountNavigation::finishLogin() {
    const Route current = m_navigation.current().route;
    if (current != Route::Login || !m_account.isLoggedIn())
        return;
    if (const auto next =
            account::accountRedirect(current, m_account.login(), m_account.timeState()))
        m_navigation.reset(*next, stateTransition(current, *next));
}

} // namespace krtek::app
