// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "frame-controller.h"
#include "page-stack.h"

#include <QQmlApplicationEngine>
#include <QQuickWindow>

namespace krtek::app {

// The window with all of its QML. It is not shown yet. The tests open the same one as the program.
class MainWindow {
public:
    explicit MainWindow(Session &session);

    // Null if it can't be created.
    QQuickWindow *window() const { return m_window; }
    // Pages and pictures then change at once.
    void setReducedMotion(bool isReduced);

private:
    void follow(Session &session);

    // The engine goes first, because its items use the others.
    FrameController m_frame;
    PageStack m_pages;
    QQmlApplicationEngine m_engine;
    QQuickWindow *m_window = nullptr;
};

} // namespace krtek::app
