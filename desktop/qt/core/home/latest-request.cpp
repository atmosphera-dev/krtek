// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/latest-request.h"

#include <QPromise>

#include <utility>
#include <vector>

namespace krtek::home {

struct LatestRequest::Request {
    Goal goal;
    Attempt attempt;
    std::function<bool()> isAllowed;
    GrowingPause pause;
    // One for each who waits for it, since a future has room for one of them.
    std::vector<QPromise<bool>> promises{};

    QFuture<bool> newFuture() {
        auto &promise = promises.emplace_back();
        promise.start();
        return promise.future();
    }
};

LatestRequest::LatestRequest(QObject *parent) : LatestRequest(Times(), parent) {}

LatestRequest::LatestRequest(const Times &times, QObject *parent)
    : QObject(parent), m_times(times) {}

LatestRequest::~LatestRequest() = default;

QFuture<bool> LatestRequest::send(Goal goal, const Attempt &attempt,
                                  const std::function<bool()> &isAllowed) {
    replace();
    const auto request = std::make_shared<Request>(goal, attempt, isAllowed, m_times.pause);
    m_latest = request;
    auto result = request->newFuture();
    QTimer::singleShot(m_times.limit, this, [this, request] { finish(request, false); });
    tryNow(request);
    return result;
}

void LatestRequest::replace() {
    if (m_latest)
        finish(m_latest, true);
}

bool LatestRequest::isSending(Goal goal) const {
    return m_latest && m_latest->goal == goal;
}

std::optional<QFuture<bool>> LatestRequest::join(Goal goal) {
    return isSending(goal) ? std::optional(m_latest->newFuture()) : std::nullopt;
}

void LatestRequest::tryNow(const std::shared_ptr<Request> &request) {
    if (request != m_latest)
        return;
    if (!request->isAllowed())
        return finish(request, true);
    request->attempt().then(this, [this, request](bool hasWorked) {
        if (hasWorked)
            return finish(request, true);
        QTimer::singleShot(request->pause.next(), this, [this, request] { tryNow(request); });
    });
}

// Only once, and not any more after something newer.
void LatestRequest::finish(std::shared_ptr<Request> request, bool hasWorked) {
    if (request != m_latest)
        return;
    m_latest.reset();
    for (auto &promise : request->promises) {
        promise.addResult(hasWorked);
        promise.finish();
    }
}

} // namespace krtek::home
