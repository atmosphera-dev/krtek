// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

#include <optional>

namespace krtek::desktop {

// From the least important one. The setting of the user hides Info and Low.
enum class Severity { Info, Low, Medium, High };

// There is one notification about each of these at a time.
enum class Subject { Tunnel, AccountTime, NewVersion, OutOfSync, Ranges, Firewall };

struct NotificationLink {
    QString url{};
    // Mullvad's page then knows the account.
    bool withLogin = false;

    bool operator==(const NotificationLink &) const = default;
};

struct Notification {
    Subject subject = Subject::Tunnel;
    Severity severity = Severity::Info;
    QString text{};
    // Not shown at all if something newer about the subject comes in a moment.
    bool waits = false;
    // Shown once in each run of the app.
    bool once = false;
    // A click opens it. Without one it opens the app.
    std::optional<NotificationLink> link{};

    bool operator==(const Notification &) const = default;
};

} // namespace krtek::desktop
