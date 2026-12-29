// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QDBusUnixFileDescriptor>
#include <QObject>

namespace krtek::app {

// Tells when the computer goes to sleep and when it wakes up. logind knows both, and waits a moment
// before it sleeps so that the app has heard of it.
class SleepWatch : public QObject {
    Q_OBJECT

public:
    explicit SleepWatch(const QDBusConnection &systemBus, QObject *parent = nullptr);

signals:
    void fallsAsleep();
    void wokeUp();

private slots:
    void onPrepareForSleep(bool isStarting);

private:
    void askToWait();

    QDBusConnection m_bus;
    // logind waits for as long as this is open, but no longer than a few seconds.
    QDBusUnixFileDescriptor m_delay;
};

} // namespace krtek::app
