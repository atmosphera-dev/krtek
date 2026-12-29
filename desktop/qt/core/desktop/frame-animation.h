// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QTimer>

#include <chrono>

namespace krtek::desktop {

// Goes from one picture of a row to another, one after the other, forwards or backwards.
class FrameAnimation : public QObject {
    Q_OBJECT

public:
    explicit FrameAnimation(std::chrono::milliseconds pace, QObject *parent = nullptr);

    int frame() const { return m_frame; }

    // Begins with the present picture, also in the middle of another way.
    void play(int end);
    void play(int start, int end);

signals:
    void frameShown(int frame);
    void finished();

private:
    void step();

    QTimer m_timer;
    int m_frame = 0;
    int m_end = 0;
};

} // namespace krtek::desktop
