// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "result.h"

#include <QFuture>
#include <QTimer>

#include <chrono>
#include <functional>

namespace krtek::account {

// Reads until when the account is paid, and not more often than needed.
//
// What was read is good for a minute, or for ten seconds when the time is over. It is read again a
// minute before the end, and after a failure, first after 8 seconds and then after twice as long each
// time. An account that doesn't exist is not asked for again.
class ExpiryReader : public QObject {
    Q_OBJECT

public:
    using Answer = QFuture<Result<QDateTime, AccountDataError>>;
    using Ask = std::function<Answer(const QString &accountNumber)>;
    using Clock = std::function<QDateTime()>;

    ExpiryReader(Ask ask, Clock clock, QObject *parent = nullptr);

    // Unless what is known is still good, or it is being read already. Another account starts over.
    void read(const QString &accountNumber);
    // What is known is wrong, or not wanted any more. An answer that is on its way doesn't count.
    void forget();
    // Mullvad has told it in another way. An answer that is on its way is older.
    void take(const QDateTime &expiry);

    // How long until it is read again by itself, if that is planned.
    std::optional<std::chrono::milliseconds> nextRead() const;

signals:
    // Missing after `forget()`.
    void changed(const std::optional<QDateTime> &expiry);

private:
    void dropAnswers();
    void know(const QDateTime &expiry);
    bool isGood() const;
    void ask();
    void onAnswer(const Result<QDateTime, AccountDataError> &answer);
    void retryLater();

    const Ask m_ask;
    const Clock m_clock;
    QString m_accountNumber;
    QDateTime m_goodUntil;
    bool m_isAsking = false;
    // Goes up when the answers before don't count any more.
    int m_era = 0;
    int m_failures = 0;
    QTimer m_next{this};
};

} // namespace krtek::account
