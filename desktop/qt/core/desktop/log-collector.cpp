// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/log-collector.h"

#include <QDir>
#include <QFile>
#include <QLoggingCategory>
#include <QProcess>
#include <QPromise>
#include <QUuid>

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.report")

// The program makes a file that can't be written, so another one takes its place.
bool removeNumber(const QString &path, const QString &accountNumber) {
    QFile file(path);
    if (!file.open(QFile::ReadOnly))
        return false;
    const QByteArray report = withoutNumber(file.readAll(), accountNumber);
    file.close();
    return file.remove() && file.open(QFile::WriteOnly | QFile::NewOnly) &&
           file.write(report) == report.size() && file.flush();
}

} // namespace

QByteArray withoutNumber(QByteArray report, const QString &accountNumber) {
    return accountNumber.isEmpty() ? report
                                   : report.replace(accountNumber.toUtf8(), "[REDACTED]"_ba);
}

LogCollector::LogCollector(const QString &program, QObject *parent)
    : QObject(parent), m_program(program) {}

// A program that still writes ends before its folder goes, or it would leave something behind.
LogCollector::~LogCollector() {
    const auto running = findChildren<QProcess *>();
    for (auto *process : running) {
        process->blockSignals(true);
        process->kill();
        process->waitForFinished();
    }
}

QFuture<std::optional<QString>> LogCollector::collect(const QString &accountNumber) {
    const auto folder = std::make_shared<QTemporaryDir>(QDir::temp().filePath(u"krtek-XXXXXX"_s));
    m_folder = folder;
    const QString file =
        folder->filePath(QUuid::createUuid().toString(QUuid::WithoutBraces) + u".log"_s);
    const auto promise = std::make_shared<QPromise<std::optional<QString>>>();
    promise->start();
    auto *process = new QProcess(this);
    process->setProcessChannelMode(QProcess::MergedChannels);
    const auto finish = [process, promise](const std::optional<QString> &result) {
        process->deleteLater();
        promise->addResult(result);
        promise->finish();
    };
    connect(process, &QProcess::finished, this,
            [process, finish, folder, file, accountNumber](int code, QProcess::ExitStatus status) {
                const bool hasWorked = status == QProcess::NormalExit && code == 0;
                if (!hasWorked)
                    qCWarning(log).noquote() << "The logs can't be collected:"
                                             << QString::fromUtf8(process->readAll()).trimmed();
                const bool isReady = hasWorked && removeNumber(file, accountNumber);
                if (hasWorked && !isReady)
                    qCWarning(log) << "The collected logs can't be prepared";
                if (!isReady)
                    folder->remove();
                finish(isReady ? std::optional(file) : std::nullopt);
            });
    connect(process, &QProcess::errorOccurred, this,
            [this, finish, folder](QProcess::ProcessError error) {
                if (error != QProcess::FailedToStart)
                    return;
                folder->remove();
                qCWarning(log).noquote() << m_program << "can't be started";
                finish({});
            });
    process->start(m_program, {u"collect"_s, u"--output"_s, file}, QProcess::ReadOnly);
    return promise->future();
}

} // namespace krtek::desktop
