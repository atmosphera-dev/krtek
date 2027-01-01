// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/notification-rules.h"

#include <QTimer>

#include <algorithm>
#include <utility>

namespace krtek::desktop {

NotificationRules::NotificationRules(std::function<Situation()> situation, QObject *parent)
    : NotificationRules(std::move(situation), Times(), parent) {}

NotificationRules::NotificationRules(std::function<Situation()> situation, Times times,
                                     QObject *parent)
    : QObject(parent), m_situation(std::move(situation)), m_times(times) {}

bool NotificationRules::mayShow(const Notification &notification) {
    const auto situation = m_situation();
    return !situation.windowVisible &&
           (situation.wantsAll || notification.severity > Severity::Low);
}

bool NotificationRules::notify(const Notification &notification) {
    if (!mayShow(notification)) {
        ++m_newest[notification.subject];
        replace(notification, 0);
        return false;
    }
    if (notification.once &&
        !m_shownOnce.insert({notification.subject, notification.severity}).second)
        return false;
    const quint64 number = ++m_newest[notification.subject];
    if (!notification.waits) {
        show(notification);
        return true;
    }
    QTimer::singleShot(m_times.wait, this, [this, notification, number] {
        if (m_newest[notification.subject] != number)
            return;
        if (mayShow(notification))
            show(notification);
        else
            replace(notification, 0);
    });
    return true;
}

bool NotificationRules::notifyTunnel(const tunnel::State &state,
                                     const std::optional<Notification> &notification) {
    using enum tunnel::Phase;
    const bool isRepeated = std::exchange(m_lastPhase, state.phase) == state.phase &&
                            (state.phase == Connected || state.phase == Disconnected);
    // With lockdown mode there is nothing to tell any more, and what was told is wrong.
    if (isAnotherTry(state, notification.has_value()) || (isRepeated && notification))
        return false;
    if (notification)
        return notify(*notification);
    withdraw(Subject::Tunnel);
    return false;
}

bool NotificationRules::isAnotherTry(const tunnel::State &state, bool isToTell) {
    switch (state.phase) {
    case tunnel::Phase::Connecting:
    case tunnel::Phase::Disconnecting:
        return m_lastError.has_value();
    case tunnel::Phase::Error: {
        const bool isSame = std::exchange(m_lastError, state.error) == state.error;
        return std::exchange(m_isErrorTold, isToTell) && isSame && isToTell;
    }
    case tunnel::Phase::Connected:
    case tunnel::Phase::Disconnected:
    case tunnel::Phase::Unknown:
        m_lastError.reset();
        return false;
    }
    Q_UNREACHABLE_RETURN(false);
}

void NotificationRules::forgetTunnel() {
    m_lastError.reset();
    withdraw(Subject::Tunnel);
}

bool NotificationRules::notifyWhile(std::optional<bool> isThere, const Notification &notification) {
    if (!isThere)
        return false;
    if (*isThere)
        return m_lasting.insert(notification.subject).second && notify(notification);
    m_lasting.erase(notification.subject);
    withdraw(notification.subject);
    return false;
}

void NotificationRules::withdraw(Subject subject) {
    if (subject == Subject::Tunnel)
        m_isErrorTold = false;
    ++m_newest[subject];
    if (const auto current = m_current.extract(subject))
        close(current.mapped().id);
    updateDot();
}

void NotificationRules::closeAll() {
    for (auto &[subject, current] : m_current)
        close(std::exchange(current.id, 0));
}

void NotificationRules::onClosed(quint64 id) {
    for (auto &[subject, current] : m_current) {
        if (current.id == id)
            current.id = 0;
    }
}

bool NotificationRules::hasDot() const {
    return std::ranges::any_of(m_current, [](const auto &entry) {
        return entry.second.notification.severity >= Severity::Medium;
    });
}

void NotificationRules::show(const Notification &notification) {
    const quint64 id = ++m_lastId;
    replace(notification, id);
    emit shown(id, notification);
    if (notification.severity == Severity::Info)
        QTimer::singleShot(m_times.info, this, [this, id, subject = notification.subject] {
            const auto current = m_current.find(subject);
            if (current != m_current.end() && current->second.id == id)
                close(std::exchange(current->second.id, 0));
        });
}

void NotificationRules::replace(const Notification &notification, quint64 id) {
    const auto before = std::exchange(m_current[notification.subject], Current{notification, id});
    close(before.id);
    updateDot();
}

void NotificationRules::close(quint64 id) {
    if (id != 0)
        emit closed(id);
}

void NotificationRules::updateDot() {
    if (std::exchange(m_hasDot, hasDot()) != hasDot())
        emit dotChanged(m_hasDot);
}

} // namespace krtek::desktop
