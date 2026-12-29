// SPDX-License-Identifier: GPL-3.0-or-later
#include "tools/pinger.h"

#include "tools/ping-command.h"

#include <QProcess>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

namespace krtek::tools {

Pinger::Pinger(const QString &program, std::chrono::milliseconds longest, QObject *parent)
    : QObject(parent), m_program(program) {
    m_limit.setSingleShot(true);
    m_limit.setInterval(longest);
    connect(&m_limit, &QTimer::timeout, this,
            [this] { finish({.outcome = ProbeOutcome::Timeout}); });
}

Pinger::~Pinger() {
    stop();
}

QFuture<PingProbe> Pinger::send(const QString &target) {
    stop();
    const auto arguments = pingArguments(target);
    if (!arguments)
        return QtFuture::makeReadyValueFuture(PingProbe());
    m_promise = QPromise<PingProbe>();
    m_promise.start();
    const auto answer = m_promise.future();
    m_process = std::make_unique<QProcess>();
    auto *process = m_process.get();
    auto environment = QProcessEnvironment::systemEnvironment();
    environment.insert(u"LC_ALL"_s, u"C"_s);
    process->setProcessEnvironment(environment);
    process->setProcessChannelMode(QProcess::MergedChannels);
    connect(process, &QProcess::finished, this,
            [this, process](int code, QProcess::ExitStatus status) {
                const bool succeeded = status == QProcess::NormalExit && code == 0;
                finish(readPingOutput(succeeded, QString::fromUtf8(process->readAll())));
            });
    connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
        if (error != QProcess::FailedToStart)
            return;
        const bool isInstalled = !QStandardPaths::findExecutable(m_program).isEmpty();
        finish(isInstalled ? PingProbe{.outcome = ProbeOutcome::NotStarted,
                                       .reason = process->errorString()}
                           : PingProbe{.outcome = ProbeOutcome::NotInstalled});
    });
    m_limit.start();
    process->start(m_program, *arguments, QProcess::ReadOnly);
    return answer;
}

void Pinger::stop() {
    if (m_process)
        finish({});
}

void Pinger::finish(const PingProbe &probe) {
    m_limit.stop();
    // The answer can lead to the next packet, so this one has to be over before.
    QProcess *process = m_process.release();
    process->disconnect(this);
    QPromise<PingProbe> promise = std::move(m_promise);
    if (process->state() == QProcess::NotRunning) {
        process->deleteLater();
    } else {
        process->kill();
        process->waitForFinished();
        delete process;
    }
    promise.addResult(probe);
    promise.finish();
}

} // namespace krtek::tools
