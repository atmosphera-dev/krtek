// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "tools/tool-calls.h"

#include <QObject>
#include <QPromise>
#include <QTimer>

#include <chrono>

class QProcess;

namespace krtek::tools {

// Runs the system's `ping`, one at a time and never through a shell.
class Pinger : public QObject {
    Q_OBJECT

public:
    explicit Pinger(const QString &program = QStringLiteral("ping"),
                    std::chrono::milliseconds longest = std::chrono::seconds(4),
                    QObject *parent = nullptr);
    ~Pinger() override;

    // Ends the one before.
    QFuture<PingProbe> send(const QString &target);
    void stop();

private:
    void finish(const PingProbe &probe);

    const QString m_program;
    std::unique_ptr<QProcess> m_process;
    QPromise<PingProbe> m_promise;
    QTimer m_limit;
};

} // namespace krtek::tools
