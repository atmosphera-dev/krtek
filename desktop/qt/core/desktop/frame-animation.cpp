// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/frame-animation.h"

namespace krtek::desktop {

FrameAnimation::FrameAnimation(std::chrono::milliseconds pace, QObject *parent) : QObject(parent) {
    m_timer.setInterval(pace);
    connect(&m_timer, &QTimer::timeout, this, &FrameAnimation::step);
}

void FrameAnimation::play(int end) {
    play(m_frame, end);
}

void FrameAnimation::play(int start, int end) {
    m_frame = start;
    m_end = end;
    m_timer.start();
    emit frameShown(m_frame);
}

void FrameAnimation::step() {
    if (m_frame == m_end) {
        m_timer.stop();
        emit finished();
        return;
    }
    m_frame += m_frame < m_end ? 1 : -1;
    emit frameShown(m_frame);
}

} // namespace krtek::desktop
