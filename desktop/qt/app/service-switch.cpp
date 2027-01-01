// SPDX-License-Identifier: GPL-3.0-or-later
#include "service-switch.h"

#include <QProcess>

#include <utility>

namespace krtek::app {

ServiceSwitch::ServiceSwitch(const QStringList &command, QObject *parent)
    : QObject(parent), m_command(command) {}

void ServiceSwitch::check() {
    auto *process = new QProcess(this);
    const quint64 number = ++m_lastCheck;
    const auto finish = [this, process, number] {
        process->deleteLater();
        if (number != m_lastCheck)
            return;
        const auto unit = desktop::readServiceUnit(process->readAllStandardOutput());
        if (std::exchange(m_unit, unit) != unit)
            emit changed();
    };
    connect(process, &QProcess::finished, this, finish);
    connect(process, &QProcess::errorOccurred, this, [finish](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finish();
    });
    process->start(m_command.first(), m_command.sliced(1), QProcess::ReadOnly);
}

} // namespace krtek::app
