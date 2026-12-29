// SPDX-License-Identifier: GPL-3.0-or-later
#include "api-test.h"

namespace krtek::app {

ApiTest::ApiTest(const Times &times, QObject *parent) : QObject(parent), m_times(times) {
    m_end.setSingleShot(true);
    connect(&m_end, &QTimer::timeout, this, &ApiTest::forget);
}

void ApiTest::waitFor(const QFuture<bool> &isReachable) {
    m_end.stop();
    setState({.isRunning = true});
    QElapsedTimer time;
    time.start();
    QFuture<bool>(isReachable).then(this, [this, time, question = ++m_question](bool works) {
        const auto left = m_times.least - time.durationElapsed();
        const auto wait = std::chrono::ceil<std::chrono::milliseconds>(left);
        QTimer::singleShot(qMax(wait, std::chrono::milliseconds(0)), this, [this, question, works] {
            if (question != m_question)
                return;
            if (m_times.shown)
                m_end.start(*m_times.shown);
            setState({.isReachable = works});
        });
    });
}

void ApiTest::forget() {
    ++m_question;
    m_end.stop();
    setState({});
}

void ApiTest::setState(const settings::AccessTest &state) {
    if (m_state == state)
        return;
    m_state = state;
    emit changed();
}

} // namespace krtek::app
