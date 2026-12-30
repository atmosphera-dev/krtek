// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "daemon-client.h"
#include "fake-service.h"

#include <QTest>

#include <unistd.h>

// Tests run as an ordinary user, and so does the fake service. The short time between two attempts
// only saves waiting.
inline krtek::service::ClientOptions optionsFor(const FakeService &service) {
    using namespace std::chrono_literals;
    return {.socket = service.socket(),
            .owner = getuid(),
            .retryAfter = 50ms,
            .answerWithin = 10s,
            .askEvery = 1h};
}

// Until the fake service has got this call. Forgets the calls before it.
inline void waitForCall(FakeService &service, const QString &call) {
    if (!QTest::qWaitFor([&] { return service.takeCalls().contains(call); }, 20'000))
        qFatal("The service never got %ls", qUtf16Printable(call));
}

// The result of a call, once it is there. Any other end of the call ends the test.
template <typename Outcome> Outcome waitFor(const QFuture<Outcome> &future) {
    if (!QTest::qWaitFor([&future] { return future.isFinished(); }, 20'000))
        qFatal("The call gets no answer");
    return future.result();
}
