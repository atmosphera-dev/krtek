// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/notification.h"

#include <QDBusConnection>
#include <QDBusServiceWatcher>
#include <QHash>
#include <QObject>

namespace krtek::app {

// Shows notifications through the service of the desktop for them. Nothing here waits for it: it may be
// slow, never answer, or not be there.
class DesktopNotifications : public QObject {
    Q_OBJECT

public:
    explicit DesktopNotifications(const QDBusConnection &bus, QObject *parent = nullptr);

    // `id` is chosen by the caller.
    void show(quint64 id, const desktop::Notification &notification);
    // Also one that the desktop has not even got yet.
    void close(quint64 id);

signals:
    // By the user or the desktop, or it could not be shown.
    void closed(quint64 id);
    // With what a window needs to come to the front, or empty.
    void clicked(quint64 id, const QString &activationToken);

private slots:
    void onClosed(uint number);
    void onAction(uint number, const QString &action);
    void onToken(uint number, const QString &token);

private:
    void onShown(quint64 id, uint number);
    void closeNumber(uint number);
    void onGone(const QString &name, const QString &before);

    QDBusConnection m_bus;
    QDBusServiceWatcher m_watcher;
    // The numbers that the desktop has given them. 0 as long as it has not answered.
    QHash<quint64, uint> m_numbers;
    QHash<uint, QString> m_tokens;
};

} // namespace krtek::app
