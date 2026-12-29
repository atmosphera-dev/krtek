// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/login-page.h"

#include "account/account-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::account {
namespace {

Message titleOf(const LoginState &login) {
    const bool isNew = login.method == LoginMethod::NewAccount;
    switch (login.phase) {
    case LoginPhase::LoggedOut:
        break;
    case LoginPhase::Working:
    case LoginPhase::TooManyDevices:
        return isNew ? translatable("login-view", "Creating account...")
                     : translatable("login-view", "Logging in...");
    case LoginPhase::Failed:
        if (login.problem == LoginProblem::ForgettingAccount)
            break;
        return isNew ? translatable("login-view", "Error")
                     : translatable("login-view", "Login failed");
    case LoginPhase::LoggedIn:
        return isNew ? translatable("login-view", "Account created")
                     : translatable("login-view", "Logged in");
    }
    return translatable("", "Log in");
}

Message problemText(LoginProblem problem) {
    switch (problem) {
    case LoginProblem::InvalidAccount:
        return translatable("login-view", "Invalid account number");
    case LoginProblem::Communication:
        return translatable("", "Unable to reach API");
    case LoginProblem::DeviceList:
        return translatable("", "Failed to fetch list of devices");
    case LoginProblem::CreatingAccount:
        return translatable("login-view", "Failed to create account");
    case LoginProblem::ForgettingAccount:
        break;
    }
    return translatable("login-view", "Unknown error");
}

QString statusOf(const LoginState &login, const Catalog &catalog) {
    const bool isNew = login.method == LoginMethod::NewAccount;
    switch (login.phase) {
    case LoginPhase::LoggedOut:
        break;
    case LoginPhase::Working:
        return catalog.text(isNew ? translatable("login-view", "Please wait")
                                  : translatable("login-view", "Checking account number"));
    case LoginPhase::TooManyDevices:
        return catalog.text(translatable("login-view", "Too many devices"));
    case LoginPhase::Failed:
        return catalog.text(problemText(login.problem));
    case LoginPhase::LoggedIn:
        return catalog.text(isNew ? translatable("login-view", "Logged in")
                                  : translatable("login-view", "Valid account number"));
    }
    return {};
}

} // namespace

LoginPage loginPage(const LoginPageInput &input, const Catalog &catalog) {
    const auto &login = input.login;
    LoginPage page{.title = catalog.text(titleOf(login)),
                   .status = statusOf(login, catalog),
                   .isWaiting = input.isUpgrading || login.phase == LoginPhase::Working,
                   .hasFailed = login.phase == LoginPhase::Failed,
                   .canType = !input.isUpgrading && (login.phase == LoginPhase::LoggedOut ||
                                                     login.phase == LoginPhase::Failed)};
    if (input.isUpgrading) {
        page.title = catalog.text(translatable("login-view", "Upgrading..."));
        page.status = catalog.text(translatable("login-view", "Finishing upgrade."));
    }
    page.isNumberWrong = page.hasFailed && login.method == LoginMethod::ExistingAccount &&
                         login.problem != LoginProblem::ForgettingAccount;
    page.canLogIn = page.canType && input.typedNumber.size() >= shortestAccountNumber;
    page.canCreate = page.canType && input.typedNumber.isEmpty();
    page.hasPlaceForSaved = page.canType ? !input.savedNumber.isEmpty() : input.hadPlaceForSaved;
    if (page.hasPlaceForSaved && !input.savedNumber.isEmpty()) {
        const TextArguments number{{u"accountNumber"_s, numberText(input.savedNumber)}};
        page.savedNumber = maskedNumber(input.savedNumber);
        page.savedName = catalog.text(
            translatable("accessibility", "Login with account number %(accountNumber)s"), number);
        page.forgetName = catalog.text(
            translatable("accessibility", "Forget account number %(accountNumber)s"), number);
    }
    return page;
}

} // namespace krtek::account
