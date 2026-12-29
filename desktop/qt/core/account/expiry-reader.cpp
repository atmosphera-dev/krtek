// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/expiry-reader.h"

#include "time-left.h"

#include <algorithm>
#include <utility>

using namespace std::chrono_literals;

namespace krtek::account {
namespace {

constexpr auto longestGood = 60s;

} // namespace

ExpiryReader::ExpiryReader(Ask ask, Clock clock, QObject *parent)
    : QObject(parent), m_ask(std::move(ask)), m_clock(std::move(clock)) {
    m_next.setSingleShot(true);
    connect(&m_next, &QTimer::timeout, this, &ExpiryReader::ask);
}

void ExpiryReader::read(const QString &accountNumber) {
    if (m_accountNumber != accountNumber) {
        forget();
        m_accountNumber = accountNumber;
    }
    if (m_isAsking || isGood())
        return;
    // Somebody wants to know it now, so the attempt that waits is this one.
    if (m_next.isActive() && m_failures > 0)
        --m_failures;
    ask();
}

// Longer than it can be good means that the clock was wrong.
bool ExpiryReader::isGood() const {
    if (!m_goodUntil.isValid())
        return false;
    const std::chrono::milliseconds left(m_clock().msecsTo(m_goodUntil));
    return left > 0ms && left <= longestGood;
}

void ExpiryReader::dropAnswers() {
    ++m_era;
    m_next.stop();
    m_isAsking = false;
    m_failures = 0;
}

void ExpiryReader::forget() {
    dropAnswers();
    m_goodUntil = {};
    emit changed(std::nullopt);
}

void ExpiryReader::take(const QDateTime &expiry) {
    dropAnswers();
    know(expiry);
}

void ExpiryReader::know(const QDateTime &expiry) {
    const auto now = m_clock();
    const auto aMinuteBefore = expiry.addSecs(-60);
    if (aMinuteBefore >= now && isCloseToExpiry(expiry, now))
        m_next.start(std::chrono::milliseconds(now.msecsTo(aMinuteBefore)));
    m_goodUntil = now.addDuration(hasExpired(expiry, now) ? 10s : longestGood);
    emit changed(expiry);
}

std::optional<std::chrono::milliseconds> ExpiryReader::nextRead() const {
    return m_next.isActive() ? std::optional(m_next.intervalAsDuration()) : std::nullopt;
}

void ExpiryReader::ask() {
    m_next.stop();
    m_isAsking = true;
    m_ask(m_accountNumber)
        .then(this, [this, era = m_era](const Result<QDateTime, AccountDataError> &answer) {
            if (era == m_era)
                onAnswer(answer);
        });
}

void ExpiryReader::onAnswer(const Result<QDateTime, AccountDataError> &answer) {
    m_isAsking = false;
    if (!answer) {
        if (answer.error() != AccountDataError::InvalidAccount)
            retryLater();
        return;
    }
    m_failures = 0;
    know(answer.value());
}

void ExpiryReader::retryLater() {
    constexpr int most = 9; // about half an hour
    m_failures = std::min(m_failures + 1, most);
    m_next.start(4s * (1 << m_failures));
}

} // namespace krtek::account
