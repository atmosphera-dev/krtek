// SPDX-License-Identifier: GPL-3.0-or-later
#include "account-controller.h"

namespace krtek::app {

AccountController::AccountController(Session &session) : m_session(session) {
    connect(&session.account, &Account::changed, this, &AccountController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &AccountController::update);
    session.account.refresh();
    update();
}

void AccountController::update() {
    const auto &account = m_session.account;
    // While the page of an account that is gone leaves, it still shows it.
    if (account.isLoggedIn())
        m_state = account::accountPage({.deviceName = account.deviceName(),
                                        .accountNumber = account.number(),
                                        .expiry = account.expiry(),
                                        .now = account.now()},
                                       m_session.catalog);
    emit changed();
}

void AccountController::copyNumber() {
    m_copyMark.copy(m_session.account.number());
}

void AccountController::openDevices() {
    m_session.navigation.push(Route::ManageDevices);
}

void AccountController::openAddTime() {
    m_session.navigation.push(Route::Expired);
}

void AccountController::openDeleteAccount() {
    m_session.navigation.push(Route::DeleteAccount);
}

void AccountController::logOut() {
    m_isLoggingOut = true;
    emit changed();
    m_session.account.logOut(account::LogoutSource::LogoutButton).then(this, [this](bool) {
        m_isLoggingOut = false;
        emit changed();
    });
}

} // namespace krtek::app
