// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/latest-request.h"

#include <QPromise>

#include <utility>

namespace krtek::home {

struct LatestRequest::Request {
    Attempt attempt;
    std::function<bool()> isAllowed;
    GrowingPause pause;
    QPromise<bool> promise{};
};

LatestRequest::LatestRequest(QObject *parent) : LatestRequest(Times(), parent) {}

LatestRequest::LatestRequest(const Times &times, QObject *parent)
    : QObject(parent), m_times(times) {}

LatestRequest::~LatestRequest() = default;

QFuture<bool> LatestRequest::send(const Attempt &attempt, const std::function<bool()> &isAllowed) {
    replace();
    const auto request = std::make_shared<Request>(attempt, isAllowed, m_times.pause);
    m_latest = request;
    request->promise.start();
    auto result = request->promise.future();
    QTimer::singleShot(m_times.limit, this, [this, request] { finish(request, false); });
    tryNow(request);
    return result;
}

void LatestRequest::replace() {
    if (m_latest)
        finish(m_latest, true);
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
    request->promise.addResult(hasWorked);
    request->promise.finish();
}

} // namespace krtek::home
