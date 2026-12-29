// SPDX-License-Identifier: GPL-3.0-or-later
#include "login-controller.h"

namespace krtek::app {

LoginController::LoginController(Session &session) : m_session(session) {
    connect(&session.account, &Account::changed, this, &LoginController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &LoginController::update);
    update();
}

void LoginController::update() {
    const auto &account = m_session.account;
    const bool hadFailed = m_state.hasFailed;
    m_state = account::loginPage({.login = account.login(),
                                  .isUpgrading = m_session.service.isPerformingPostUpgrade(),
                                  .typedNumber = account.number(),
                                  .savedNumber = account.savedNumber(),
                                  .hadPlaceForSaved = m_state.hasPlaceForSaved},
                                 m_session.catalog);
    emit changed();
    // While the page slides away, the keys are for the next one.
    if (m_state.hasFailed && !hadFailed && m_session.navigation.current().route == Route::Login)
        emit loginFailed();
}

void LoginController::typeNumber(const QString &number) {
    m_session.account.typeNumber(number);
}

void LoginController::logIn() {
    if (m_state.canLogIn)
        m_session.account.logIn(number());
}

void LoginController::useSavedNumber() {
    m_session.account.logIn(m_session.account.savedNumber());
}

void LoginController::createAccount() {
    if (m_session.account.savedNumber().isEmpty())
        return m_session.account.createAccount();
    m_asksToCreate = true;
    emit changed();
}

void LoginController::forgetSavedNumber() {
    m_asksToForget = true;
    emit changed();
}

void LoginController::closeQuestion() {
    m_asksToCreate = false;
    m_asksToForget = false;
    emit changed();
}

void LoginController::confirmCreating() {
    closeQuestion();
    m_session.account.createAccount();
}

void LoginController::confirmForgetting() {
    closeQuestion();
    m_session.account.forgetSavedNumber();
}

} // namespace krtek::app
