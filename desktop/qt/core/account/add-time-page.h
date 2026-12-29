// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-time.h"
#include "account/login-state.h"
#include "catalog.h"
#include "tunnel-state.h"

namespace krtek::account {

// Whether nothing gets through at the moment, so that no page of the web opens.
bool isInternetBlocked(const tunnel::State &tunnel);

// The page to add time. For a new account it is the first one, and shows its number.
struct AddTimePage {
    Q_GADGET
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(bool isNewAccount MEMBER isNewAccount)
    Q_PROPERTY(QString accountNumber MEMBER accountNumber)
    Q_PROPERTY(QString deviceName MEMBER deviceName)
    Q_PROPERTY(QString message MEMBER message)
    Q_PROPERTY(QString buyText MEMBER buyText)
    Q_PROPERTY(bool canBuy MEMBER canBuy)
    Q_PROPERTY(bool hasDisconnect MEMBER hasDisconnect)

public:
    QString title{};
    bool isNewAccount = false;
    QString accountNumber{};
    QString deviceName{};
    QString message{};
    QString buyText{};
    // With lockdown mode the button asks to turn it off first.
    bool canBuy = false;
    bool isLockedDown = false;
    // The internet is blocked, but not by lockdown mode.
    bool hasDisconnect = false;

    bool operator==(const AddTimePage &) const = default;
};

struct AddTimeInput {
    LoginState login{};
    TimeState time = TimeState::Normal;
    QString accountNumber{};
    QString deviceName{};
    bool isBlocked = false;
    bool lockdownMode = false;
};

AddTimePage addTimePage(const AddTimeInput &input, const Catalog &catalog);

} // namespace krtek::account
