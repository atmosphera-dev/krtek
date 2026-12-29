// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QFuture>
#include <QObject>

#include <optional>

namespace krtek::desktop {

// What the program gets that writes all logs into one file. It replaces the number of the account there.
QStringList collectArguments(const QString &file, const QString &accountNumber);

// Collects the logs of the app and the service for the user to read.
class LogCollector : public QObject {
    Q_OBJECT

public:
    explicit LogCollector(const QString &program = QStringLiteral("krtek-problem-report"),
                          QObject *parent = nullptr);

    // The new file, or nothing if that failed.
    QFuture<std::optional<QString>> collect(const QString &accountNumber);

private:
    const QString m_program;
};

} // namespace krtek::desktop
