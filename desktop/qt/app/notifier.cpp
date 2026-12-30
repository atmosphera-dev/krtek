// SPDX-License-Identifier: GPL-3.0-or-later
#include "notifier.h"

#include "desktop/notification-texts.h"

namespace krtek::app {

using Contact = service::ServiceState::Contact;
using desktop::ExpiryReminder;
using desktop::Subject;

Notifier::Notifier(const Catalog &catalog, const Preferences &preferences,
                   const service::ServiceState &service, const Account &account,
                   const Connection &connection, const Versions &versions, Links &links,
                   const QDBusConnection &bus, std::function<bool()> isWindowVisible,
                   QObject *parent)
    : QObject(parent), m_catalog(catalog), m_service(service), m_account(account),
      m_connection(connection), m_versions(versions), m_links(links),
      m_rules([isWindowVisible = std::move(isWindowVisible), &preferences] {
          return desktop::NotificationRules::Situation{
              .windowVisible = isWindowVisible(),
              .wantsAll = preferences.values().enableSystemNotifications};
      }),
      m_desktop(bus), m_accountNumber(accountNumber()) {
    using desktop::NotificationRules;
    using Service = service::ServiceState;
    m_reminderTimer.setSingleShot(true);
    connect(&m_reminderTimer, &QTimer::timeout, this, &Notifier::lookAtTime);
    connect(&m_rules, &NotificationRules::dotChanged, this, &Notifier::dotChanged);
    connect(&m_rules, &NotificationRules::shown, this,
            [this](quint64 id, const desktop::Notification &notification) {
                if (notification.link)
                    m_shownLinks.insert(id, *notification.link);
                m_desktop.show(id, notification);
            });
    connect(&m_rules, &NotificationRules::closed, this, [this](quint64 id) {
        m_shownLinks.remove(id);
        m_desktop.close(id);
    });
    connect(&m_desktop, &DesktopNotifications::clicked, this, &Notifier::onClicked);
    connect(&m_desktop, &DesktopNotifications::closed, this, [this](quint64 id) {
        m_shownLinks.remove(id);
        m_rules.onClosed(id);
    });

    connect(&service, &Service::contactChanged, this, &Notifier::onContactChanged);
    connect(&service, &Service::contactLost, this, &Notifier::onContactLost);
    connect(&service, &Service::networksChanged, this, &Notifier::onNetworksChanged);
    connect(&service, &Service::deviceChanged, this, &Notifier::onDeviceChanged);
    connect(&connection, &Connection::stateChanged, this, &Notifier::onTunnelChanged);
    // That the time is over is said while Mullvad is off.
    connect(&connection, &Connection::stateChanged, this, &Notifier::lookAtTime);
    connect(&account, &Account::changed, this, &Notifier::lookAtTime);
    connect(&versions, &Versions::changed, this, &Notifier::lookAtVersions);
}

Notifier::~Notifier() {
    m_rules.closeAll();
}

// What was said about the tunnel is old as soon as the service goes or answers again.
void Notifier::onContactChanged() {
    if (m_service.contact() != Contact::Connected)
        m_rules.forgetTunnel();
}

// Nothing was lost while Mullvad was off, or when the app itself has left because the computer sleeps.
void Notifier::onContactLost(bool planned) {
    if (!planned && m_connection.state().phase != tunnel::Phase::Disconnected)
        m_rules.notify(desktop::contactLostNotification(m_catalog));
}

void Notifier::onTunnelChanged() {
    const auto &state = m_connection.state();
    const auto &excluded = m_service.settings().splitTunnel;
    const bool hasExcludedApps =
        excluded.enabled && !excluded.apps.isEmpty() && m_service.isSplitTunnelSupported();
    const auto &local = m_service.networks().local;
    const bool blocks = !local || !local->mullvadTable;
    m_rules.notifyTunnel(state,
                         desktop::tunnelNotification(state, hasExcludedApps, blocks, m_catalog));
}

void Notifier::onNetworksChanged() {
    const auto &local = m_service.networks().local;
    if (!local)
        return;
    m_rules.notifyWhile(local->unprotected.has_value(),
                        desktop::unprotectedNotification(m_catalog));
    // While there is none, the text only names the subject.
    const auto problem = local->mullvadTable;
    const bool isNews = m_rules.notifyWhile(
        problem.has_value(),
        desktop::tableNotification(problem.value_or(networks::MullvadTableProblem::Refused),
                                   m_catalog));
    // It may just have said that Mullvad blocks.
    if (isNews)
        m_rules.withdraw(Subject::Tunnel);
}

QString Notifier::accountNumber() const {
    return m_account.isLoggedIn() ? m_account.number() : QString();
}

void Notifier::onDeviceChanged() {
    const QString before = std::exchange(m_accountNumber, accountNumber());
    if (before == m_accountNumber)
        return;
    m_reminder.forget();
    m_rules.withdraw(Subject::AccountTime);
}

void Notifier::lookAtTime() {
    remindOfTime();
    // A timer can't wait for more than 24 days.
    constexpr std::chrono::milliseconds longest = std::chrono::days(1);
    const auto expiry = m_account.isLoggedIn() ? m_account.expiry() : std::nullopt;
    if (const auto wait = m_reminder.nextLook(expiry, m_account.now()))
        m_reminderTimer.start(std::min(*wait, longest));
    else
        m_reminderTimer.stop();
}

void Notifier::remindOfTime() {
    const auto now = m_account.now();
    const auto &expiry = m_account.expiry();
    switch (m_reminder.look(m_account.isLoggedIn() ? expiry : std::nullopt, now,
                            m_connection.state().phase == tunnel::Phase::Disconnected)) {
    case ExpiryReminder::News::Nothing:
        return;
    case ExpiryReminder::News::AllGood:
        return m_rules.withdraw(Subject::AccountTime);
    case ExpiryReminder::News::SoonOver:
        m_rules.notify(desktop::timeNotification(*expiry, now, m_catalog));
        return;
    case ExpiryReminder::News::Over:
        m_rules.notify(desktop::timeOverNotification(m_catalog));
        return;
    }
}

void Notifier::lookAtVersions() {
    if (m_service.contact() != Contact::Connected)
        return;
    const bool isConsistent = m_versions.isConsistent();
    if (isConsistent)
        m_rules.withdraw(Subject::OutOfSync);
    else
        m_rules.notify(desktop::outOfSyncNotification(m_catalog));
    if (const auto news = desktop::versionNotification(m_versions.info(), isConsistent, m_catalog))
        m_rules.notify(*news);
    else
        m_rules.withdraw(Subject::NewVersion);
}

void Notifier::onClicked(quint64 id, const QString &activationToken) {
    const auto link = m_shownLinks.constFind(id);
    if (link == m_shownLinks.cend())
        return emit openRequested(activationToken);
    if (link->withLogin)
        m_links.openWithLogin(QUrl(link->url));
    else
        m_links.open(QUrl(link->url));
}

} // namespace krtek::app
