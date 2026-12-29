// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDateTime>

#include <chrono>
#include <optional>

namespace krtek::desktop {

// When to remind of the time that the account has left: three days before, and then twice a day.
class ExpiryReminder {
public:
    enum class News {
        Nothing,
        // There is enough time again.
        AllGood,
        SoonOver,
        Over,
    };

    // Call it whenever something about the time may have changed, and when `nextLook` says. That it is
    // over is only worth a word while Mullvad is off, because otherwise the error of the tunnel tells it.
    News look(const std::optional<QDateTime> &expiry, const QDateTime &now, bool isDisconnected);
    // How long until there is something to remind of, if nothing changes before. Missing without a time,
    // and when it is over.
    std::optional<std::chrono::milliseconds> nextLook(const std::optional<QDateTime> &expiry,
                                                      const QDateTime &now) const;
    // Another account, or none.
    void forget() { m_last.reset(); }

private:
    std::optional<QDateTime> m_last;
};

} // namespace krtek::desktop
