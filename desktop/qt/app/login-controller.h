// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/login-page.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

class LoginController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::account::LoginPage state READ state NOTIFY changed)
    Q_PROPERTY(QString number READ number NOTIFY changed)
    // Whether these questions are open.
    Q_PROPERTY(bool asksToCreate READ asksToCreate NOTIFY changed)
    Q_PROPERTY(bool asksToForget READ asksToForget NOTIFY changed)

public:
    explicit LoginController(Session &session);

    const account::LoginPage &state() const { return m_state; }
    QString number() const { return m_session.account.number(); }
    bool asksToCreate() const { return m_asksToCreate; }
    bool asksToForget() const { return m_asksToForget; }

    Q_INVOKABLE void typeNumber(const QString &number);
    Q_INVOKABLE void logIn();
    Q_INVOKABLE void useSavedNumber();
    // These ask before a saved number gets lost.
    Q_INVOKABLE void createAccount();
    Q_INVOKABLE void forgetSavedNumber();
    Q_INVOKABLE void closeQuestion();
    Q_INVOKABLE void confirmCreating();
    Q_INVOKABLE void confirmForgetting();

signals:
    void changed();
    // The user has to change the number or try again.
    void loginFailed();

private:
    void update();

    Session &m_session;
    account::LoginPage m_state;
    bool m_asksToCreate = false;
    bool m_asksToForget = false;
};

} // namespace krtek::app
