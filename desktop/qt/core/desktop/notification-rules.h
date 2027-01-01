// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/notification.h"
#include "tunnel-state.h"

#include <QObject>

#include <chrono>
#include <functional>
#include <map>
#include <set>

namespace krtek::desktop {

// Decides which notification the desktop shows, for how long, and whether the icon in the tray has a dot.
//
// About each subject only the newest one counts. It counts until something newer comes or it is
// withdrawn, also after the user has closed it, or if it was never shown because the window is open.
class NotificationRules : public QObject {
    Q_OBJECT

public:
    struct Situation {
        // The user sees everything there already.
        bool windowVisible = false;
        // The setting. Without it only the important ones are shown.
        bool wantsAll = true;
    };
    struct Times {
        std::chrono::milliseconds wait{500};
        std::chrono::milliseconds info{4000};
    };

    explicit NotificationRules(std::function<Situation()> situation, QObject *parent = nullptr);
    NotificationRules(std::function<Situation()> situation, Times times, QObject *parent = nullptr);

    // Whether it is shown, now or in a moment.
    bool notify(const Notification &notification);
    // The service repeats a state when it learns more about it. That is no news. Neither is an error that comes
    // again, because the service goes on trying after it.
    bool notifyTunnel(const tunnel::State &state, const std::optional<Notification> &notification);
    // For a new connection to the service, or none: the next error is told again, even the same one.
    void forgetTunnel();
    // About something that lasts, once for each time that it begins. Without `isThere` nobody knows.
    bool notifyWhile(std::optional<bool> isThere, const Notification &notification);
    // It doesn't apply any more.
    void withdraw(Subject subject);
    // The user looks at the window.
    void closeAll();
    // The desktop has closed it, or could not show it.
    void onClosed(quint64 id);

    bool hasDot() const;

signals:
    // Each one that is shown gets a number of its own.
    void shown(quint64 id, const krtek::desktop::Notification &notification);
    void closed(quint64 id);
    void dotChanged(bool hasDot);

private:
    struct Current {
        Notification notification;
        // 0 while it isn't on the screen.
        quint64 id = 0;
    };

    bool mayShow(const Notification &notification);
    // Whether this is a step of another try, or the same error after it, and the user knows about that one.
    bool isAnotherTry(const tunnel::State &state, bool isToTell);
    void show(const Notification &notification);
    void replace(const Notification &notification, quint64 id);
    void close(quint64 id);
    void updateDot();

    const std::function<Situation()> m_situation;
    const Times m_times;
    std::map<Subject, Current> m_current;
    // Goes up with each notification, so that one that waits can see that it is not the newest any more.
    std::map<Subject, quint64> m_newest;
    // The subject and the severity name one of those that are shown once.
    std::set<std::pair<Subject, Severity>> m_shownOnce;
    quint64 m_lastId = 0;
    tunnel::Phase m_lastPhase = tunnel::Phase::Unknown;
    // The one that the service goes on trying after, with every detail, since the text depends on them.
    std::optional<tunnel::ErrorDetails> m_lastError;
    // Not if there was nothing to tell about it, or if that was withdrawn.
    bool m_isErrorTold = false;
    // What `notifyWhile` was told to be there.
    std::set<Subject> m_lasting;
    bool m_hasDot = false;
};

} // namespace krtek::desktop
