// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QFuture>
#include <QObject>
#include <QTemporaryDir>

#include <memory>
#include <optional>

namespace krtek::desktop {

// The report without the number of the account, as `krtek-problem-report --redact` does it: every place
// with exactly these digits. Numbers of 16 digits are already gone, the program removes those by itself.
QByteArray withoutNumber(QByteArray report, const QString &accountNumber);

// Collects the logs of the app and the service for the user to read. A program writes them into a folder
// that only the user can enter. The number of the account is not given to it, because everybody on the
// computer can read the arguments of a program.
class LogCollector : public QObject {
    Q_OBJECT

public:
    explicit LogCollector(const QString &program = QStringLiteral("krtek-problem-report"),
                          QObject *parent = nullptr);
    ~LogCollector() override;

    // The new file, or nothing if that failed. It is there until the next one or the end of Krtek, because
    // the user can still attach it to an issue after they have left the page.
    QFuture<std::optional<QString>> collect(const QString &accountNumber);

private:
    const QString m_program;
    // Of the newest report. While a program still writes into an older one, that one stays too.
    std::shared_ptr<QTemporaryDir> m_folder;
};

} // namespace krtek::desktop
