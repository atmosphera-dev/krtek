// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/login-state.h"
#include "catalog.h"

namespace krtek::account {

// Everything that the page for logging in shows, besides the number that is typed.
struct LoginPage {
    Q_GADGET
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(bool isWaiting MEMBER isWaiting)
    Q_PROPERTY(bool hasFailed MEMBER hasFailed)
    Q_PROPERTY(bool isNumberWrong MEMBER isNumberWrong)
    Q_PROPERTY(bool canType MEMBER canType)
    Q_PROPERTY(bool canLogIn MEMBER canLogIn)
    Q_PROPERTY(bool canCreate MEMBER canCreate)
    Q_PROPERTY(bool hasPlaceForSaved MEMBER hasPlaceForSaved)
    Q_PROPERTY(QString savedNumber MEMBER savedNumber)
    Q_PROPERTY(QString savedName MEMBER savedName)
    Q_PROPERTY(QString forgetName MEMBER forgetName)

public:
    QString title{};
    // What happens with the login, or why it failed.
    QString status{};
    bool isWaiting = false;
    bool hasFailed = false;
    // The field gets another color.
    bool isNumberWrong = false;
    // Also whether the saved account can be used.
    bool canType = false;
    bool canLogIn = false;
    bool canCreate = false;
    // While somebody logs in, the place of the saved account stays as it is, so nothing moves.
    bool hasPlaceForSaved = false;
    // Masked, or empty if there is none.
    QString savedNumber{};
    QString savedName{}; // for screen readers
    QString forgetName{};

    bool operator==(const LoginPage &) const = default;
};

struct LoginPageInput {
    LoginState login{};
    bool isUpgrading = false;
    QString typedNumber{};
    QString savedNumber{};
    bool hadPlaceForSaved = false;
};

LoginPage loginPage(const LoginPageInput &input, const Catalog &catalog);

} // namespace krtek::account
