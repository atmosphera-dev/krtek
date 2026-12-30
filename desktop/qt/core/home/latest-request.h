// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "growing-pause.h"

#include <QFuture>
#include <QObject>
#include <QTimer>

#include <functional>
#include <memory>
#include <optional>

namespace krtek::home {

// Sends what the user wanted last, wherever that was clicked. The service may be restarting, so it is sent
// again and again for ten seconds if it has to be, but never after something newer.
class LatestRequest : public QObject {
    Q_OBJECT

public:
    // Whether it has worked.
    using Attempt = std::function<QFuture<bool>()>;
    enum class Goal { Connected, Disconnected };
    struct Times {
        GrowingPause pause{std::chrono::milliseconds(500), std::chrono::seconds(2)};
        std::chrono::milliseconds limit = std::chrono::seconds(10);
    };

    explicit LatestRequest(QObject *parent = nullptr);
    LatestRequest(const Times &times, QObject *parent = nullptr);
    ~LatestRequest() override;

    // False if it never worked. A service that hangs may still do it later. True also if something newer was
    // wanted, whose own result counts then, and if it is not allowed any more, for example after a logout.
    QFuture<bool> send(
        Goal goal, const Attempt &attempt,
        const std::function<bool()> &isAllowed = [] { return true; });
    // Something else is wanted now, which is not sent from here.
    void replace();

    bool isSending(Goal goal) const;
    // What is still being sent. Ends as that one does. Nothing if it is about something else, or if there is none.
    std::optional<QFuture<bool>> join(Goal goal);

private:
    struct Request;
    void tryNow(const std::shared_ptr<Request> &request);
    // By value, because `m_latest` is one of them and is given up in here.
    void finish(std::shared_ptr<Request> request, bool hasWorked);

    const Times m_times;
    std::shared_ptr<Request> m_latest;
};

} // namespace krtek::home
