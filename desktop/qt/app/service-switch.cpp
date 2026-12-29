// SPDX-License-Identifier: GPL-3.0-or-later
#include "service-switch.h"

#include <QProcess>

namespace krtek::app {

ServiceSwitch::ServiceSwitch(const QStringList &command, QObject *parent)
    : QObject(parent), m_command(command) {}

void ServiceSwitch::check() {
    auto *process = new QProcess(this);
    const quint64 number = ++m_lastCheck;
    const auto finish = [this, process, number] {
        process->deleteLater();
        if (number == m_lastCheck)
            take(process->readAllStandardOutput());
    };
    // It ends with an error if the service isn't active, but still prints its state.
    connect(process, &QProcess::finished, this, finish);
    connect(process, &QProcess::errorOccurred, this, [finish](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finish();
    });
    process->start(m_command.first(), m_command.sliced(1), QProcess::ReadOnly);
}

// A service that has failed is not turned off, and one that is starting will be there soon.
void ServiceSwitch::take(const QByteArray &answer) {
    const bool isTurnedOff = answer.trimmed() == "inactive";
    if (isTurnedOff == m_isTurnedOff)
        return;
    m_isTurnedOff = isTurnedOff;
    emit changed();
}

} // namespace krtek::app
