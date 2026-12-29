// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QFuture>
#include <QObject>
#include <QSet>

#include <chrono>

class QProcess;

namespace krtek::desktop {

// Starts apps outside of the tunnel, with a program that takes the command as its arguments. There is no
// shell in between. They live on when Krtek ends.
class AppStarter : public QObject {
    Q_OBJECT

public:
    // One that is still there after `startTime` has started.
    explicit AppStarter(const QString &program = QStringLiteral("krtek-exclude"),
                        std::chrono::milliseconds startTime = std::chrono::milliseconds(200),
                        QObject *parent = nullptr);
    ~AppStarter() override;

    // False if the app could not be started.
    QFuture<bool> start(const QStringList &command);

private:
    const QString m_program;
    const std::chrono::milliseconds m_startTime;
    QSet<QProcess *> m_running;
};

} // namespace krtek::desktop
