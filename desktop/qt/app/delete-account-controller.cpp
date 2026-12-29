// SPDX-License-Identifier: GPL-3.0-or-later
#include "delete-account-controller.h"

#include "grouped-text.h"

namespace krtek::app {

using account::DeletionProblem;

void DeleteAccountController::goOn() {
    m_session.navigation.push(Route::DeleteAccountConfirmation);
}

DeletionController::DeletionController(Session &session)
    : m_session(session), m_question(session.navigation.leaveGuard()),
      m_openedAt(session.account.now()) {
    connect(&session.catalog, &Catalog::languageChanged, this, &DeletionController::changed);
    connect(&session.account, &Account::changed, this, &DeletionController::leaveWithoutAccount);
}

QString DeletionController::lostTime() const {
    return account::lostTimeText(m_session.account.expiry(), m_openedAt, m_session.catalog);
}

QString DeletionController::numberProblem() const {
    return m_problem == DeletionProblem::NumberDiffers
               ? account::deletionProblemText(*m_problem, m_session.catalog)
               : QString();
}

QString DeletionController::problem() const {
    return m_problem && m_problem != DeletionProblem::NumberDiffers
               ? account::deletionProblemText(*m_problem, m_session.catalog)
               : QString();
}

void DeletionController::typeNumber(const QString &text) {
    m_number = ungrouped(text, {});
    m_problem.reset();
    emit changed();
}

void DeletionController::deleteAccount() {
    if (m_isDeleting)
        return;
    m_problem = account::numberProblem(m_number, m_session.account.number());
    m_isDeleting = !m_problem;
    m_question.setState(false, m_isDeleting);
    emit changed();
    if (m_isDeleting)
        m_session.account.deleteAccount(m_number).then(
            this, [this](const Result<Done, account::DeletionError> &answer) { onAnswer(answer); });
}

void DeletionController::onAnswer(const Result<Done, account::DeletionError> &answer) {
    if (answer) {
        // There is no account to go back to.
        m_question.leaveSaved(
            [this] { m_session.navigation.reset(Route::AccountDeleted, PageTransition::Push); });
        return;
    }
    m_isDeleting = false;
    m_question.setState(false, false);
    m_problem = account::deletionProblem(answer.error());
    leaveWithoutAccount();
}

// Deleting the account also logs out, and then the answer decides what comes next. A session that ends for
// another reason leaves nothing to delete. Without an answer it can end because the account is gone, and
// the user has to be able to read that.
void DeletionController::leaveWithoutAccount() {
    emit changed();
    if (m_session.account.isLoggedIn() || m_isDeleting ||
        m_problem == DeletionProblem::MayBeDeleted ||
        m_session.navigation.current().route != Route::DeleteAccountConfirmation)
        return;
    m_session.navigation.reset(Route::Main, PageTransition::Pop);
}

void DeletionController::cancel() {
    m_session.navigation.popOrMain();
}

AccountDeletedController::AccountDeletedController(Session &session) : m_session(session) {
    connect(&session.catalog, &Catalog::languageChanged, this,
            &AccountDeletedController::textChanged);
}

void AccountDeletedController::openLogin() {
    m_session.navigation.resetAbove(Route::Main, Route::Login);
}

} // namespace krtek::app
