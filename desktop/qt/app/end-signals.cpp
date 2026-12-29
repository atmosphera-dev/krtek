// SPDX-License-Identifier: GPL-3.0-or-later
#include "end-signals.h"

#include <cerrno>
#include <csignal>
#include <fcntl.h>
#include <unistd.h>

namespace krtek::app {
namespace {

constexpr int endSignals[] = {SIGINT, SIGTERM};
// What the handler writes to, and what the app reads from.
int pipeEnds[2] = {-1, -1};

// It runs in the middle of anything, and almost nothing is allowed there.
void onSignal(int) {
    const int before = errno;
    const char byte = 0;
    [[maybe_unused]] const auto written = write(pipeEnds[1], &byte, 1);
    errno = before;
}

} // namespace

EndSignals::EndSignals(QObject *parent) : QObject(parent) {
    if (pipe2(pipeEnds, O_CLOEXEC | O_NONBLOCK) != 0)
        qFatal("There is no pipe for signals");
    m_arrivals.setSocket(pipeEnds[0]);
    connect(&m_arrivals, &QSocketNotifier::activated, this, &EndSignals::read);
    m_arrivals.setEnabled(true);

    struct sigaction action = {};
    action.sa_handler = onSignal;
    action.sa_flags = static_cast<int>(SA_RESTART | SA_RESETHAND);
    sigemptyset(&action.sa_mask);
    for (const int signal : endSignals)
        sigaction(signal, &action, nullptr);
}

EndSignals::~EndSignals() {
    for (const int signal : endSignals)
        std::signal(signal, SIG_DFL);
    m_arrivals.setEnabled(false);
    for (int &end : pipeEnds)
        close(std::exchange(end, -1));
}

void EndSignals::read() {
    char byte = 0;
    while (::read(pipeEnds[0], &byte, 1) > 0) {
    }
    emit received();
}

} // namespace krtek::app
