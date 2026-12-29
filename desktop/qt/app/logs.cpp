// SPDX-License-Identifier: GPL-3.0-or-later
#include "logs.h"

#include <QLoggingCategory>
#include <QMutex>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.logs")

// Messages come from all threads.
QMutex mutex;
LogFile *current = nullptr;
QtMessageHandler toConsole = nullptr;

void handle(QtMsgType type, const QMessageLogContext &context, const QString &text) {
    if (belongsInLogFile(type, QString::fromLatin1(context.category))) {
        const QString line = logLine(type, QDateTime::currentDateTime(), withoutSecrets(text));
        const QMutexLocker locker(&mutex);
        if (current)
            current->write(line);
    }
    // The last one, because a fatal message ends the program there.
    toConsole(type, context, text);
}

} // namespace

Logs::Logs(const QString &folder) : m_file(folder) {
    if (!m_file.isOpen())
        qCWarning(log).noquote() << "There is no log file:" << m_file.problem();
    {
        const QMutexLocker locker(&mutex);
        current = &m_file;
    }
    toConsole = qInstallMessageHandler(handle);
}

Logs::~Logs() {
    qInstallMessageHandler(toConsole);
    const QMutexLocker locker(&mutex);
    current = nullptr;
}

} // namespace krtek::app
