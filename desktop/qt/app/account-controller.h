// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-page.h"
#include "copy-mark.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

class AccountController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::account::AccountPage state READ state NOTIFY changed)
    Q_PROPERTY(krtek::app::CopyMark *copyMark READ copyMark CONSTANT)
    Q_PROPERTY(bool isLoggingOut READ isLoggingOut NOTIFY changed)

public:
    explicit AccountController(Session &session);

    const account::AccountPage &state() const { return m_state; }
    CopyMark *copyMark() { return &m_copyMark; }
    bool isLoggingOut() const { return m_isLoggingOut; }

    Q_INVOKABLE void copyNumber();
    Q_INVOKABLE void openDevices();
    Q_INVOKABLE void openAddTime();
    Q_INVOKABLE void openDeleteAccount();
    Q_INVOKABLE void logOut();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    account::AccountPage m_state;
    CopyMark m_copyMark;
    bool m_isLoggingOut = false;
};

} // namespace krtek::app
