// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "connection.h"
#include "desktop-notifications.h"
#include "desktop/expiry-reminder.h"
#include "desktop/notification-rules.h"
#include "links.h"
#include "versions.h"

namespace krtek::app {

// Tells the user what they have to know while the window is closed.
class Notifier : public QObject {
    Q_OBJECT

public:
    Notifier(const Catalog &catalog, const Preferences &preferences,
             const service::ServiceState &service, const Account &account,
             const Connection &connection, const Versions &versions, Links &links,
             const QDBusConnection &bus, std::function<bool()> isWindowVisible,
             QObject *parent = nullptr);
    // No notification outlives the app.
    ~Notifier() override;

    // The user looks at the window.
    void onWindowActive() { m_rules.closeAll(); }
    bool hasDot() const { return m_rules.hasDot(); }

signals:
    void dotChanged(bool hasDot);
    // A click on a notification that is not about a page of the web.
    void openRequested(const QString &activationToken);

private:
    void onContactChanged();
    void onContactLost(bool planned);
    void onTunnelChanged();
    void onNetworksChanged();
    // Of the account that is logged in, or empty.
    QString accountNumber() const;
    void onDeviceChanged();
    void lookAtTime();
    void remindOfTime();
    void lookAtVersions();
    void onClicked(quint64 id, const QString &activationToken);

    const Catalog &m_catalog;
    const service::ServiceState &m_service;
    const Account &m_account;
    const Connection &m_connection;
    const Versions &m_versions;
    Links &m_links;
    desktop::NotificationRules m_rules;
    desktop::ExpiryReminder m_reminder;
    // Until the next reminder. It stands still while the computer sleeps, but the account tells when the
    // clock has jumped, and that sets it again.
    QTimer m_reminderTimer;
    DesktopNotifications m_desktop;
    QString m_accountNumber;
    // Where a click on the ones that are shown leads.
    QHash<quint64, desktop::NotificationLink> m_shownLinks;
};

} // namespace krtek::app
