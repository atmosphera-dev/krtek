// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/app-starter.h"

#include <QLoggingCategory>
#include <QProcess>
#include <QPromise>
#include <QTimer>

#include <memory>

namespace krtek::desktop {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.apps")

// The end of a QProcess is the end of its program, so these stay until Krtek ends.
void leaveAlone(QProcess *process) {
    static auto *const left = new QList<QProcess *>;
    process->disconnect();
    left->append(process);
}

} // namespace

AppStarter::AppStarter(const QString &program, std::chrono::milliseconds startTime, QObject *parent)
    : QObject(parent), m_program(program), m_startTime(startTime) {}

AppStarter::~AppStarter() {
    for (auto *process : std::as_const(m_running)) {
        process->disconnect(this);
        leaveAlone(process);
    }
}

QFuture<bool> AppStarter::start(const QStringList &command) {
    const auto promise = std::make_shared<QPromise<bool>>();
    promise->start();
    // Only the first answer counts: what becomes of the app later is not about its start.
    const auto answer = [promise](bool hasStarted) {
        if (promise->future().isFinished())
            return;
        promise->addResult(hasStarted);
        promise->finish();
    };
    auto *process = new QProcess;
    m_running.insert(process);
    const auto forget = [this, process] {
        m_running.remove(process);
        process->deleteLater();
    };
    using Flag = QProcess::UnixProcessFlag;
    process->setUnixProcessParameters(Flag::CreateNewSession | Flag::ResetSignalHandlers);
    process->setStandardInputFile(QProcess::nullDevice());
    process->setStandardOutputFile(QProcess::nullDevice());
    process->setStandardErrorFile(QProcess::nullDevice());
    connect(process, &QProcess::finished, this,
            [answer, forget](int code, QProcess::ExitStatus status) {
                const bool hasFailed = status == QProcess::NormalExit && code == 1;
                answer(!hasFailed);
                forget();
            });
    connect(process, &QProcess::errorOccurred, this,
            [this, answer, forget](QProcess::ProcessError error) {
                if (error != QProcess::FailedToStart)
                    return;
                qCWarning(log).noquote() << m_program << "can't be started";
                answer(false);
                forget();
            });
    process->start(m_program, command);
    QTimer::singleShot(m_startTime, this, [answer] { answer(true); });
    return promise->future();
}

} // namespace krtek::desktop
