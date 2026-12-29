// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/log-collector.h"

#include <QDir>
#include <QLoggingCategory>
#include <QProcess>
#include <QPromise>
#include <QUuid>

#include <memory>

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.report")

} // namespace

QStringList collectArguments(const QString &file, const QString &accountNumber) {
    QStringList arguments{u"collect"_s, u"--output"_s, file};
    if (!accountNumber.isEmpty())
        arguments << u"--redact"_s << accountNumber;
    return arguments;
}

LogCollector::LogCollector(const QString &program, QObject *parent)
    : QObject(parent), m_program(program) {}

QFuture<std::optional<QString>> LogCollector::collect(const QString &accountNumber) {
    const QString file =
        QDir::temp().filePath(QUuid::createUuid().toString(QUuid::WithoutBraces) + u".log"_s);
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
            [process, finish, file](int code, QProcess::ExitStatus status) {
                const bool hasWorked = status == QProcess::NormalExit && code == 0;
                if (!hasWorked)
                    qCWarning(log).noquote() << "The logs can't be collected:"
                                             << QString::fromUtf8(process->readAll()).trimmed();
                finish(hasWorked ? std::optional(file) : std::nullopt);
            });
    connect(process, &QProcess::errorOccurred, this, [this, finish](QProcess::ProcessError error) {
        if (error != QProcess::FailedToStart)
            return;
        qCWarning(log).noquote() << m_program << "can't be started";
        finish({});
    });
    process->start(m_program, collectArguments(file, accountNumber), QProcess::ReadOnly);
    return promise->future();
}

} // namespace krtek::desktop
