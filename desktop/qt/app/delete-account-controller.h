// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/delete-account.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The first page, which only explains. That the user agrees is asked again each time it opens.
class DeleteAccountController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")

public:
    explicit DeleteAccountController(Session &session) : m_session(session) {}

    Q_INVOKABLE void goOn();

private:
    Session &m_session;
};

// The page where the user enters the number of the account.
class DeletionController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(krtek::account::DeletionWarning warning READ warning NOTIFY changed)
    // What gets lost, or empty.
    Q_PROPERTY(QString lostTime READ lostTime NOTIFY changed)
    Q_PROPERTY(QString number READ number NOTIFY changed)
    // Of the field, and of everything else.
    Q_PROPERTY(QString numberProblem READ numberProblem NOTIFY changed)
    Q_PROPERTY(QString problem READ problem NOTIFY changed)
    Q_PROPERTY(QStringList problems READ problems NOTIFY changed)
    Q_PROPERTY(bool isDeleting READ isDeleting NOTIFY changed)

public:
    explicit DeletionController(Session &session);

    account::DeletionWarning warning() const { return account::deletionWarning(m_session.catalog); }
    QString lostTime() const;
    const QString &number() const { return m_number; }
    QString numberProblem() const;
    QString problem() const;
    QStringList problems() const { return account::deletionProblems(m_session.catalog); }
    bool isDeleting() const { return m_isDeleting; }

    Q_INVOKABLE void typeNumber(const QString &text);
    Q_INVOKABLE void deleteAccount();
    Q_INVOKABLE void cancel();

signals:
    void changed();

private:
    void leaveWithoutAccount();
    void onAnswer(const Result<Done, account::DeletionError> &answer);

    Session &m_session;
    // Nobody can leave while the account is being deleted.
    LeaveQuestion m_question;
    // The days that are left don't change while the user reads about them.
    const QDateTime m_openedAt;
    QString m_number;
    std::optional<account::DeletionProblem> m_problem;
    bool m_isDeleting = false;
};

class AccountDeletedController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")

    Q_PROPERTY(QString text READ text NOTIFY textChanged)

public:
    explicit AccountDeletedController(Session &session);

    QString text() const { return account::farewellText(m_session.catalog); }

    Q_INVOKABLE void openLogin();

signals:
    void textChanged();

private:
    Session &m_session;
};

} // namespace krtek::app
